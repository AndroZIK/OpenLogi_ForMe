//! Illustrator's active tool, read by a script it runs through its COM
//! automation interface.
//!
//! The running Illustrator is only looked up, never started. It is asked only
//! while the wheel turns.

use std::sync::LazyLock;

use super::super::photoshop::{BrushWatch, ToolAnswer};
use super::photoshop::{BrushReader, foreground_is, is_refusal, registered_instance, text_method};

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
    let tool = registered_instance("Illustrator.Application")
        .and_then(|illustrator| text_method(&illustrator, "DoJavaScript", ACTIVE_TOOL_SCRIPT));
    match tool {
        Ok(tool) => ToolAnswer::Tool(tool),
        Err(error) if is_refusal(&error) => ToolAnswer::Refused,
        Err(error) => {
            tracing::debug!(%error, "Illustrator could not be asked for its tool");
            ToolAnswer::Unavailable
        }
    }
}
