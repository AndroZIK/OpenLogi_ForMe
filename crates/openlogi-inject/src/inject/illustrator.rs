//! Illustrator's tools, by the names its scripts give them.

/// Whether `]` and `[` resize `tool`.
///
/// The Paintbrush is the "Adobe Brush Tool". The symbolism tools, from the
/// Symbol Sprayer to the Symbol Styler, share one diameter.
pub(super) fn has_brush_size(tool: &str) -> bool {
    tool.ends_with("Brush Tool") || tool == "Adobe Eraser Tool" || tool.starts_with("Adobe Symbol ")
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
    fn an_illustrator_that_cannot_be_asked_is_never_sent_a_bracket() {
        let now = Instant::now();
        let mut watch = BrushWatch::illustrator();
        assert!(!watch.has_brush(&ToolAnswer::Unavailable, now));
        assert!(watch.has_brush(&ToolAnswer::Tool("Adobe Eraser Tool".into()), now));
        assert!(!watch.has_brush(&ToolAnswer::Unavailable, now));
    }
}
