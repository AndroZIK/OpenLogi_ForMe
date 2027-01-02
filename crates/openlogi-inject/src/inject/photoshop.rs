//! What a value step does in Photoshop, which depends on the active tool.
//!
//! Only Photoshop knows its tool, and it can take long to answer, or answer
//! only once a dialog closes. [`ToolReader`] therefore asks through a
//! [`Question`] and goes on with the last answer when none comes in time.

use std::time::{Duration, Instant};

use openlogi_core::binding::{KeyCombo, ValueStep};

use super::question::Question;

/// How long an answer stands while the wheel keeps turning. A hand that changes
/// the tool pauses for longer than this.
const ANSWER_LIFETIME: Duration = Duration::from_millis(250);

/// The longest a step waits for Photoshop, short enough to feel immediate.
const ANSWER_TIMEOUT: Duration = Duration::from_millis(150);

/// A refusal that lasts this long is a state Photoshop is in, not a moment of
/// work.
const LASTING_REFUSAL: Duration = Duration::from_millis(500);

/// How long the very first answer is waited for before Photoshop counts as one
/// that cannot be asked.
const FIRST_ANSWER_TIMEOUT: Duration = Duration::from_secs(1);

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

/// Photoshop has four: for text and for a selection in its shape, each also
/// vertical.
fn is_type_tool(tool: &str) -> bool {
    tool.starts_with("type")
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

    /// `None` while a zoom step is still being gathered, and while nothing is
    /// known about Photoshop yet, which may be editing text. A tool nobody could
    /// name keeps the brush size, which is what the step does in other apps.
    pub(super) fn chord(&mut self, step: ValueStep) -> Option<KeyCombo> {
        let tool = self.tools.active_tool();
        let (brush, text) = (
            tool.is_none_or(has_brush_size),
            tool.is_some_and(is_type_tool),
        );
        let known = tool.is_some();
        if self.tools.awaits_first_answer() {
            return None;
        }
        if text && self.tools.is_refusing_for(Duration::ZERO) {
            return Some(step.caret_step().key());
        }
        // Brush keys would be typed into text that is being edited.
        let patience = if known {
            LASTING_REFUSAL
        } else {
            Duration::ZERO
        };
        if brush && !self.tools.is_refusing_for(patience) {
            return Some(step.brush_key());
        }
        self.zoom
            .advance(step, Instant::now())
            .then(|| step.zoom_key())
    }

    /// Keeps the tool known between steps. Photoshop cannot be asked for it
    /// any more once text is being edited.
    pub(super) fn watch(&mut self) {
        self.tools.watch();
    }
}

/// Tells whether there is a brush to resize, from one answer after another.
/// Where there is none, the caller scrolls, which is always harmless.
pub(super) struct BrushWatch {
    /// Whether a tool, given the app's name for it, has a brush size.
    has_brush_size: fn(&str) -> bool,
    /// What is assumed of an app that cannot be asked at all.
    brush_when_unavailable: bool,
    brush_seen: Option<Instant>,
}

impl BrushWatch {
    /// Most work in Photoshop is done with a brush, and the wheel would never
    /// change its size again if an unavailable answer meant that there is none.
    pub(super) const fn photoshop() -> Self {
        Self {
            has_brush_size,
            brush_when_unavailable: true,
            brush_seen: None,
        }
    }

    /// Most of Illustrator's tools have no brush, and the brush keys would be
    /// typed into text that is being edited.
    pub(super) const fn illustrator() -> Self {
        Self {
            has_brush_size: super::illustrator::has_brush_size,
            brush_when_unavailable: false,
            brush_seen: None,
        }
    }

    pub(super) fn has_brush(&mut self, answer: &ToolAnswer, now: Instant) -> bool {
        match answer {
            ToolAnswer::Tool(tool) => {
                self.brush_seen = (self.has_brush_size)(tool).then_some(now);
                self.brush_seen.is_some()
            }
            // A moment's work under the brush, unless it lasts: then it may be
            // text, which the brush keys would be typed into.
            ToolAnswer::Refused => self
                .brush_seen
                .is_some_and(|seen| now.saturating_duration_since(seen) < LASTING_REFUSAL),
            ToolAnswer::Unavailable => self.brush_when_unavailable,
        }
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

/// What Photoshop or Illustrator says when asked for its tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum ToolAnswer {
    /// The app's identifier for the active tool.
    Tool(String),
    /// The app runs but takes no questions. It does so for as long as text is
    /// edited, a transformation is pending or a dialog is open, and for a
    /// moment while it works.
    Refused,
    /// No running instance was found.
    Unavailable,
}

/// The active tool, as of the last answer.
pub(super) struct ToolReader {
    question: Question<ToolAnswer>,
    answered_at: Option<Instant>,
    tool: Option<String>,
    /// Since when every answer has been a refusal.
    refused_since: Option<Instant>,
}

impl ToolReader {
    pub(super) fn new(question: Question<ToolAnswer>) -> Self {
        Self {
            question,
            answered_at: None,
            tool: None,
            refused_since: None,
        }
    }

    fn active_tool(&mut self) -> Option<&str> {
        // An answer that was left waiting may be out of date, and is then only
        // the reason to ask again.
        self.take_answer(Duration::ZERO);
        if !self.is_fresh() {
            // A question that has already timed out once is only looked in on,
            // so a busy Photoshop delays one step and not every one.
            let wait = ANSWER_TIMEOUT.saturating_sub(self.question.ask().elapsed());
            self.take_answer(wait);
        }
        self.tool.as_deref()
    }

    /// Asks without waiting for the answer, which the next call picks up.
    fn watch(&mut self) {
        self.take_answer(Duration::ZERO);
        self.question.ask();
    }

    fn awaits_first_answer(&mut self) -> bool {
        self.answered_at.is_none() && self.question.ask().elapsed() < FIRST_ANSWER_TIMEOUT
    }

    fn is_fresh(&self) -> bool {
        self.answered_at
            .is_some_and(|at| at.elapsed() <= ANSWER_LIFETIME)
    }

    fn take_answer(&mut self, wait: Duration) {
        let Some(answer) = self.question.answer(wait) else {
            return;
        };
        self.answered_at = Some(answer.at);
        if answer.value == ToolAnswer::Refused {
            self.refused_since.get_or_insert(answer.at);
        } else {
            self.refused_since = None;
        }
        if let ToolAnswer::Tool(tool) = answer.value {
            self.tool = Some(tool);
        }
    }

    fn is_refusing_for(&self, duration: Duration) -> bool {
        self.refused_since
            .is_some_and(|since| since.elapsed() >= duration)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use openlogi_core::binding::CaretStep;

    use super::*;

    fn reader(read: impl FnMut() -> ToolAnswer + Send + 'static) -> ToolReader {
        ToolReader::new(Question::spawn("photoshop-test", move || read).expect("a thread"))
    }

    /// Has the first answer already.
    fn steps(read: impl FnMut() -> ToolAnswer + Send + 'static) -> Steps {
        let mut steps = Steps::new(reader(read));
        next_answer(&mut steps);
        steps
    }

    /// Asks again and waits however long a busy machine takes.
    fn next_answer(steps: &mut Steps) {
        let before = steps.tools.answered_at;
        steps.tools.question.ask();
        steps.tools.take_answer(Duration::from_secs(5));
        assert_ne!(steps.tools.answered_at, before, "an answer");
    }

    fn tool(name: &str) -> ToolAnswer {
        ToolAnswer::Tool(name.into())
    }

    /// Answers once with `first`, and refuses from then on.
    fn then_refuses(first: ToolAnswer) -> impl FnMut() -> ToolAnswer + Send + 'static {
        let mut first = Some(first);
        move || first.take().unwrap_or(ToolAnswer::Refused)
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
        let mut steps = steps(|| tool("paintbrushTool"));
        for step in [ValueStep::Increase, ValueStep::Decrease] {
            assert_eq!(steps.chord(step), Some(step.brush_key()));
        }
    }

    #[test]
    fn another_tool_zooms_on_every_second_step() {
        let mut steps = steps(|| tool("moveTool"));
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
        let mut steps = steps(|| ToolAnswer::Unavailable);
        let step = ValueStep::Increase;
        assert_eq!(steps.chord(step), Some(step.brush_key()));
    }

    #[test]
    fn text_being_edited_gets_its_cursor_moved() {
        let mut steps = steps(then_refuses(tool("typeCreateOrEditTool")));
        // The type tool alone is a tool without a brush.
        assert_eq!(steps.chord(ValueStep::Increase), None);
        next_answer(&mut steps);
        for (step, key) in [
            (ValueStep::Increase, CaretStep::Left),
            (ValueStep::Decrease, CaretStep::Right),
        ] {
            assert_eq!(steps.chord(step), Some(key.key()));
        }
    }

    /// The tool can be picked and the text entered without touching the wheel.
    #[test]
    fn a_watched_type_tool_is_known_before_its_text_is_edited() {
        let mut steps = Steps::new(reader(then_refuses(tool("typeCreateOrEditTool"))));
        let deadline = Instant::now() + Duration::from_secs(5);
        while steps.tools.tool.is_none() && Instant::now() < deadline {
            steps.watch();
            std::thread::sleep(Duration::from_millis(5));
        }
        next_answer(&mut steps);
        assert_eq!(
            steps.chord(ValueStep::Increase),
            Some(CaretStep::Left.key())
        );
    }

    /// `[` and `]` would be typed into text that is edited under a tool nobody
    /// saw, as after a double click on a text layer.
    #[test]
    fn a_lasting_refusal_never_types_a_bracket() {
        let step = ValueStep::Increase;
        let mut brush = steps(then_refuses(tool("paintbrushTool")));
        assert_eq!(brush.chord(step), Some(step.brush_key()));
        next_answer(&mut brush);
        assert_eq!(
            brush.chord(step),
            Some(step.brush_key()),
            "a moment's work is no reason to give the brush up"
        );
        std::thread::sleep(LASTING_REFUSAL);
        assert_eq!(brush.chord(step), None);
        assert_eq!(brush.chord(step), Some(step.zoom_key()));

        let mut unknown = steps(|| ToolAnswer::Refused);
        assert_eq!(unknown.chord(step), None);
        assert_eq!(unknown.chord(step), Some(step.zoom_key()));
    }

    /// The first answer may come late, and may be that text is being edited.
    #[test]
    fn nothing_is_pressed_before_the_first_answer() {
        let (_release, held) = channel::<()>();
        let mut steps = Steps::new(reader(move || {
            let _ = held.recv();
            ToolAnswer::Refused
        }));
        let step = ValueStep::Increase;
        assert_eq!(steps.chord(step), None);
        std::thread::sleep(FIRST_ANSWER_TIMEOUT);
        assert_eq!(
            steps.chord(step),
            Some(step.brush_key()),
            "a Photoshop that never answers keeps the brush size"
        );
    }

    #[test]
    fn only_a_tool_with_a_brush_size_is_resized() {
        let now = Instant::now();
        let mut watch = BrushWatch::photoshop();
        assert!(watch.has_brush(&tool("eraserTool"), now));
        assert!(!watch.has_brush(&tool("moveTool"), now));
        assert!(
            !watch.has_brush(&ToolAnswer::Refused, now),
            "the brush was put down before"
        );
        assert!(watch.has_brush(&ToolAnswer::Unavailable, now));
    }

    #[test]
    fn a_refusal_keeps_the_brush_for_a_moment_only() {
        let now = Instant::now();
        let mut watch = BrushWatch::photoshop();
        assert!(!watch.has_brush(&ToolAnswer::Refused, now));
        assert!(watch.has_brush(&tool("paintbrushTool"), now));
        assert!(watch.has_brush(&ToolAnswer::Refused, now + LASTING_REFUSAL / 2));
        assert!(!watch.has_brush(&ToolAnswer::Refused, now + LASTING_REFUSAL));
    }

    #[test]
    fn a_silent_photoshop_delays_one_step_and_is_asked_once() {
        let (release, held) = channel::<()>();
        let mut reader = reader(move || {
            held.recv()
                .map_or(ToolAnswer::Unavailable, |()| tool("moveTool"))
        });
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
