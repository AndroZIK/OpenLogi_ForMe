//! What a value step does in Photoshop, which depends on the active tool.
//!
//! Only Photoshop knows its tool, and it can take long to answer, or answer
//! only once a dialog closes. [`ToolReader`] therefore asks on a thread of its
//! own and goes on with the last answer when none comes in time.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use openlogi_core::binding::{KeyCombo, ValueStep};

/// How long an answer stands while the wheel keeps turning. A hand that changes
/// the tool pauses for longer than this.
const ANSWER_LIFETIME: Duration = Duration::from_millis(250);

/// The longest a step waits for Photoshop, short enough to feel immediate.
const ANSWER_TIMEOUT: Duration = Duration::from_millis(150);

/// A zoom step is as large as several brush steps, so it takes this many.
const STEPS_PER_ZOOM: u8 = 2;

/// Steps further apart belong to separate turns of the wheel.
const ZOOM_DECAY: Duration = Duration::from_millis(300);

/// Tools with a brush size whose identifier does not say "brush".
const BRUSH_TOOLS: [&str; 14] = [
    "backgroundEraserTool",
    "blurTool",
    "burnInTool",
    "cloneStampTool",
    "dodgeTool",
    "eraserTool",
    "magicStampTool",
    "patternStampTool",
    "pencilTool",
    "quickSelectTool",
    "removeTool",
    "saturationTool",
    "sharpenTool",
    "smudgeTool",
];

/// Whether `]` and `[` resize `tool`, given Photoshop's identifier for it.
fn has_brush_size(tool: &str) -> bool {
    BRUSH_TOOLS.contains(&tool) || tool.to_ascii_lowercase().contains("brush")
}

/// Turns value steps into the chords Photoshop gets.
pub(super) struct Steps {
    tools: ToolReader,
    zoom: ZoomPacer,
}

impl Steps {
    pub(super) fn new(tools: ToolReader) -> Self {
        Self {
            tools,
            zoom: ZoomPacer::default(),
        }
    }

    /// `None` while a zoom step is still being gathered. A tool nobody could
    /// name keeps the brush size, which is what the step does in other apps.
    pub(super) fn chord(&mut self, step: ValueStep) -> Option<KeyCombo> {
        let tool = self.tools.active_tool();
        if tool.is_none_or(has_brush_size) {
            return Some(step.brush_key());
        }
        self.zoom
            .advance(step, Instant::now())
            .then(|| step.zoom_key())
    }
}

#[derive(Default)]
struct ZoomPacer {
    gathered: Option<(ValueStep, u8, Instant)>,
}

impl ZoomPacer {
    /// Whether this step completes a zoom step.
    fn advance(&mut self, step: ValueStep, now: Instant) -> bool {
        let count = match self.gathered {
            Some((previous, count, at))
                if previous == step && now.saturating_duration_since(at) <= ZOOM_DECAY =>
            {
                count + 1
            }
            _ => 1,
        };
        let complete = count >= STEPS_PER_ZOOM;
        self.gathered = (!complete).then_some((step, count, now));
        complete
    }
}

/// The active tool, as of the last answer.
pub(super) struct ToolReader {
    requests: Sender<()>,
    answers: Receiver<Option<String>>,
    /// A question is out, so another one would only queue behind it.
    asked: bool,
    answered_at: Option<Instant>,
    tool: Option<String>,
}

impl ToolReader {
    /// `read` runs on a thread of its own, and may block.
    pub(super) fn spawn(
        mut read: impl FnMut() -> Option<String> + Send + 'static,
    ) -> std::io::Result<Self> {
        let (requests, asked) = channel::<()>();
        let (reply, answers) = channel();
        std::thread::Builder::new()
            .name("photoshop-tool".into())
            .spawn(move || {
                while asked.recv().is_ok() {
                    if reply.send(read()).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            requests,
            answers,
            asked: false,
            answered_at: None,
            tool: None,
        })
    }

    fn active_tool(&mut self) -> Option<&str> {
        let fresh = self
            .answered_at
            .is_some_and(|at| at.elapsed() <= ANSWER_LIFETIME);
        if !fresh {
            self.refresh();
        }
        self.tool.as_deref()
    }

    fn refresh(&mut self) {
        // A question that has already timed out once is only looked in on, so a
        // busy Photoshop delays one step and not every one.
        let wait = if self.asked {
            Duration::ZERO
        } else {
            self.asked = self.requests.send(()).is_ok();
            ANSWER_TIMEOUT
        };
        match self.answers.recv_timeout(wait) {
            Ok(answer) => {
                self.asked = false;
                self.answered_at = Some(Instant::now());
                // No answer does not mean no tool: Photoshop refuses questions
                // while it is busy.
                if answer.is_some() {
                    self.tool = answer;
                }
            }
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steps(read: impl FnMut() -> Option<String> + Send + 'static) -> Steps {
        let mut tools = ToolReader::spawn(read).expect("a thread starts");
        // A loaded machine may take longer than one step waits.
        let deadline = Instant::now() + Duration::from_secs(5);
        while tools.answered_at.is_none() && Instant::now() < deadline {
            tools.refresh();
        }
        Steps::new(tools)
    }

    #[test]
    fn tools_with_a_brush_size_are_told_from_the_rest() {
        for tool in [
            "paintbrushTool",
            "pencilTool",
            "eraserTool",
            "cloneStampTool",
            "spotHealingBrushTool",
            "historyBrushTool",
            "smudgeTool",
            "quickSelectTool",
        ] {
            assert!(has_brush_size(tool), "{tool}");
        }
        for tool in [
            "moveTool",
            "magicEraserTool",
            "marqueeRectTool",
            "typeCreateOrEditTool",
            "zoomTool",
            "handTool",
        ] {
            assert!(!has_brush_size(tool), "{tool}");
        }
    }

    #[test]
    fn a_brush_changes_size_on_every_step() {
        let mut steps = steps(|| Some("paintbrushTool".into()));
        for step in [ValueStep::Increase, ValueStep::Decrease] {
            assert_eq!(steps.chord(step), Some(step.brush_key()));
        }
    }

    #[test]
    fn another_tool_zooms_on_every_second_step() {
        let mut steps = steps(|| Some("moveTool".into()));
        let step = ValueStep::Increase;
        assert_eq!(steps.chord(step), None);
        assert_eq!(steps.chord(step), Some(step.zoom_key()));
        assert_eq!(steps.chord(step), None);
        // Turning back starts over.
        assert_eq!(steps.chord(ValueStep::Decrease), None);
        assert_eq!(
            steps.chord(ValueStep::Decrease),
            Some(ValueStep::Decrease.zoom_key())
        );
    }

    #[test]
    fn steps_of_separate_turns_do_not_add_up_to_a_zoom() {
        let mut pacer = ZoomPacer::default();
        let start = Instant::now();
        assert!(!pacer.advance(ValueStep::Increase, start));
        let later = start + ZOOM_DECAY + Duration::from_millis(1);
        assert!(!pacer.advance(ValueStep::Increase, later));
        assert!(pacer.advance(ValueStep::Increase, later));
    }

    #[test]
    fn an_unknown_tool_keeps_the_brush_size() {
        let mut steps = steps(|| None);
        let step = ValueStep::Increase;
        assert_eq!(steps.chord(step), Some(step.brush_key()));
    }

    #[test]
    fn a_refused_question_keeps_the_last_tool() {
        let mut answers = vec![None, Some("moveTool".to_owned())];
        let mut reader = ToolReader::spawn(move || answers.pop().flatten()).expect("a thread");
        reader.refresh();
        reader.refresh();
        assert_eq!(reader.tool.as_deref(), Some("moveTool"));
    }

    #[test]
    fn a_silent_photoshop_delays_one_step_and_is_asked_once() {
        let (release, held) = channel::<()>();
        let mut reader = ToolReader::spawn(move || {
            held.recv().ok()?;
            Some("moveTool".into())
        })
        .expect("a thread");
        assert_eq!(reader.active_tool(), None);
        let second = Instant::now();
        assert_eq!(reader.active_tool(), None);
        assert!(second.elapsed() < ANSWER_TIMEOUT);

        // One release answers the one question that is out.
        release.send(()).expect("the reader waits");
        let deadline = Instant::now() + Duration::from_secs(5);
        while reader.active_tool().is_none() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(reader.tool.as_deref(), Some("moveTool"));
    }
}
