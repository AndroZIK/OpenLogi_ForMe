//! Scripts that the running Illustrator runs through its COM automation
//! interface: one names its active tool, the others run menu commands.
//!
//! Illustrator is only looked up, never started. It is asked for its tool only
//! while the wheel turns.

use std::sync::LazyLock;
use std::sync::mpsc::{Sender, channel};

use openlogi_core::binding::IllustratorCommand;
use windows::core::Result;

use super::super::illustrator::script;
use super::super::photoshop::{BrushWatch, ToolAnswer};
use super::photoshop::{
    BrushReader, enter_apartment, foreground_is, is_refusal, registered_instance, text_method,
};

/// `getSelectedToolName` fails while a selection tool is active, and is missing
/// in old versions. Both read as a tool without a name.
const ACTIVE_TOOL_SCRIPT: &str =
    "(function () { try { return app.getSelectedToolName(); } catch (error) { return \"\"; } })()";

pub(super) static BRUSH: LazyLock<BrushReader> = LazyLock::new(|| {
    BrushReader::spawn("illustrator-brush", active_tool, BrushWatch::illustrator())
});

pub(super) fn is_foreground() -> bool {
    foreground_is("illustrator.exe")
}

fn active_tool() -> ToolAnswer {
    match run_script(ACTIVE_TOOL_SCRIPT) {
        Ok(tool) => ToolAnswer::Tool(tool),
        Err(error) if is_refusal(&error) => ToolAnswer::Refused,
        Err(error) => {
            tracing::debug!(%error, "Illustrator could not be asked for its tool");
            ToolAnswer::Unavailable
        }
    }
}

static COMMANDS: LazyLock<Option<Sender<IllustratorCommand>>> = LazyLock::new(|| {
    start()
        .inspect_err(|error| tracing::warn!(%error, "could not start the Illustrator thread"))
        .ok()
});

/// Returns at once: a command on a large selection can take long.
pub(super) fn run(command: IllustratorCommand) {
    if let Some(commands) = &*COMMANDS {
        // A thread that is gone has logged why.
        let _ = commands.send(command);
    }
}

fn start() -> std::io::Result<Sender<IllustratorCommand>> {
    let (sender, queued) = channel();
    std::thread::Builder::new()
        .name("illustrator-commands".into())
        .spawn(move || {
            if let Err(error) = enter_apartment() {
                tracing::warn!(%error, "no COM apartment to run Illustrator commands from");
            }
            for command in queued {
                if !is_foreground() {
                    tracing::warn!(?command, "Illustrator is not in front");
                    continue;
                }
                match run_script(&script(command)) {
                    Ok(problem) if problem.is_empty() => {}
                    Ok(problem) => tracing::warn!(?command, problem, "the command was not run"),
                    Err(error) => tracing::warn!(?command, %error, "Illustrator was not reached"),
                }
            }
        })?;
    Ok(sender)
}

fn run_script(script: &str) -> Result<String> {
    text_method(
        &registered_instance("Illustrator.Application")?,
        "DoJavaScript",
        script,
    )
}
