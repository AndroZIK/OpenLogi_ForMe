//! Illustrator's tools, by the names its scripts give them, and the scripts that
//! run its menu commands.
//!
//! The names of the menu commands are not documented by Adobe. They are those
//! that script authors have listed for Illustrator 2021 and later.

use openlogi_core::binding::IllustratorCommand;

/// Whether `]` and `[` resize `tool`.
///
/// The Paintbrush is the "Adobe Brush Tool". The symbolism tools, from the
/// Symbol Sprayer to the Symbol Styler, share one diameter.
pub(super) fn has_brush_size(tool: &str) -> bool {
    tool.ends_with("Brush Tool") || tool == "Adobe Eraser Tool" || tool.starts_with("Adobe Symbol ")
}

/// A script that runs `command`, and returns an empty text or why it did not.
///
/// It checks the selection first: a command with nothing to act on opens a
/// dialog or fails, and the text being edited counts as a selection too.
pub(super) fn script(command: IllustratorCommand) -> String {
    let steps = match menu(command) {
        Menu::Pathfinder(effect) => format!(
            "{SELECTION}
            var grouped = selected.length === 1 && selected[0].typename === 'GroupItem';
            if (selected.length < 2 && !grouped) return 'fewer than two objects are selected';
            if (!grouped) app.executeMenuCommand('group');
            app.executeMenuCommand('{effect}');
            app.executeMenuCommand('expandStyle');"
        ),
        Menu::OnSelection(name) => format!("{SELECTION} app.executeMenuCommand('{name}');"),
        Menu::OnDocument(name) => format!("app.executeMenuCommand('{name}');"),
    };
    format!(
        "(function () {{ try {{
            if (!app.documents.length) return 'no document is open';
            {steps}
            return '';
        }} catch (error) {{ return String(error); }} }})()"
    )
}

const SELECTION: &str = "var selected = app.activeDocument.selection;
            if (!selected || selected.typename === 'TextRange' || !selected.length)
                return 'no object is selected';";

enum Menu {
    /// A live effect on a group, which then becomes plain paths as the
    /// Pathfinder panel makes them.
    Pathfinder(&'static str),
    OnSelection(&'static str),
    OnDocument(&'static str),
}

const fn menu(command: IllustratorCommand) -> Menu {
    match command {
        IllustratorCommand::Unite => Menu::Pathfinder("Live Pathfinder Add"),
        IllustratorCommand::MinusFront => Menu::Pathfinder("Live Pathfinder Subtract"),
        IllustratorCommand::Intersect => Menu::Pathfinder("Live Pathfinder Intersect"),
        IllustratorCommand::Exclude => Menu::Pathfinder("Live Pathfinder Exclude"),
        IllustratorCommand::Divide => Menu::Pathfinder("Live Pathfinder Divide"),
        IllustratorCommand::OutlineStroke => Menu::OnSelection("OffsetPath v22"),
        IllustratorCommand::ExpandAppearance => Menu::OnSelection("expandStyle"),
        IllustratorCommand::ReleaseClippingMask => Menu::OnSelection("releaseMask"),
        IllustratorCommand::BringToFront => Menu::OnSelection("sendToFront"),
        IllustratorCommand::BringForward => Menu::OnSelection("sendForward"),
        IllustratorCommand::SendBackward => Menu::OnSelection("sendBackward"),
        IllustratorCommand::SendToBack => Menu::OnSelection("sendToBack"),
        IllustratorCommand::AlignLeft => Menu::OnSelection("Horizontal Align Left"),
        IllustratorCommand::AlignHorizontalCenter => Menu::OnSelection("Horizontal Align Center"),
        IllustratorCommand::AlignRight => Menu::OnSelection("Horizontal Align Right"),
        IllustratorCommand::AlignTop => Menu::OnSelection("Vertical Align Top"),
        IllustratorCommand::AlignVerticalCenter => Menu::OnSelection("Vertical Align Center"),
        IllustratorCommand::AlignBottom => Menu::OnSelection("Vertical Align Bottom"),
        IllustratorCommand::Lock => Menu::OnSelection("lock"),
        IllustratorCommand::UnlockAll => Menu::OnDocument("unlockAll"),
        IllustratorCommand::Hide => Menu::OnSelection("hide"),
        IllustratorCommand::ShowAll => Menu::OnDocument("showAll"),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::super::photoshop::{BrushWatch, ToolAnswer};
    use super::*;

    #[test]
    fn tools_with_a_brush_size_are_told_from_the_rest() {
        for tool in [
            "Adobe Brush Tool",
            "Adobe Blob Brush Tool",
            "Adobe Eraser Tool",
            "Adobe Symbol Sprayer Tool",
            "Adobe Symbol Styler Tool",
        ] {
            assert!(has_brush_size(tool), "{tool}");
        }
        for tool in [
            // A selection tool, which Illustrator cannot name.
            "",
            "Adobe Type Tool",
            "Adobe Pen Tool",
            "Adobe Freehand Erase Tool",
            "Adobe Symmetry Tool",
            "Adobe Planar Paintbucket Tool",
        ] {
            assert!(!has_brush_size(tool), "{tool}");
        }
    }

    #[test]
    fn only_commands_for_the_whole_document_run_without_a_selection() {
        for &command in IllustratorCommand::ALL {
            let script = script(command);
            let for_document = matches!(
                command,
                IllustratorCommand::UnlockAll | IllustratorCommand::ShowAll
            );
            assert_eq!(!script.contains(SELECTION), for_document, "{command:?}");
            assert!(script.contains("app.executeMenuCommand('"), "{command:?}");
        }
    }

    #[test]
    fn an_illustrator_that_cannot_be_asked_is_never_sent_a_bracket() {
        let now = Instant::now();
        let mut watch = BrushWatch::illustrator();
        assert!(!watch.has_brush(&ToolAnswer::Unavailable, now));
        assert!(watch.has_brush(&ToolAnswer::Tool("Adobe Eraser Tool".into()), now));
        assert!(!watch.has_brush(&ToolAnswer::Unavailable, now));
    }
}
