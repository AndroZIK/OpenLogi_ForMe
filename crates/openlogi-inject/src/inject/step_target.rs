//! Whether there is something to step, as far as the last answer knows.
//!
//! Only the app in front can tell, whether it edits text or has a brush in
//! hand, and a busy one answers late, so the caller is never kept waiting for
//! it.

use std::time::Duration;

use super::StepTarget;
use super::question::{Answer, Question};

/// How long an answer stands without being asked for again.
const ANSWER_LIFETIME: Duration = Duration::from_millis(250);

/// How long an answer still serves while its successor is on the way, so that
/// a wheel that keeps turning does not stall at every new question.
const ANSWER_GRACE: Duration = Duration::from_secs(1);

/// An app that takes longer counts as one with nothing to step.
const ANSWER_TIMEOUT: Duration = Duration::from_millis(150);

pub(super) struct TargetReader {
    question: Question<bool>,
    last: Option<Answer<bool>>,
}

impl TargetReader {
    pub(super) fn new(question: Question<bool>) -> Self {
        Self {
            question,
            last: None,
        }
    }

    pub(super) fn read(&mut self) -> StepTarget {
        if let Some(answer) = self.question.answer(Duration::ZERO) {
            self.last = Some(answer);
        }
        if let Some(known) = self.known(ANSWER_LIFETIME) {
            return known;
        }
        let asked_at = self.question.ask();
        if let Some(known) = self.known(ANSWER_GRACE) {
            return known;
        }
        if asked_at.elapsed() <= ANSWER_TIMEOUT {
            StepTarget::Pending
        } else {
            StepTarget::Absent
        }
    }

    /// For one press, which has no later event that could pick the answer up.
    pub(super) fn read_now(&mut self) -> StepTarget {
        let focus = self.read();
        if focus != StepTarget::Pending {
            return focus;
        }
        if let Some(answer) = self.question.answer(ANSWER_TIMEOUT) {
            self.last = Some(answer);
        }
        self.known(ANSWER_LIFETIME).unwrap_or(StepTarget::Absent)
    }

    fn known(&self, lifetime: Duration) -> Option<StepTarget> {
        self.last
            .as_ref()
            .filter(|answer| answer.at.elapsed() <= lifetime)
            .map(|answer| {
                if answer.value {
                    StepTarget::Present
                } else {
                    StepTarget::Absent
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Instant;

    use super::*;

    fn reader(ask: impl FnMut() -> bool + Send + 'static) -> TargetReader {
        TargetReader::new(Question::spawn("step-target-test", move || ask).expect("a thread"))
    }

    fn settled(reader: &mut TargetReader) -> StepTarget {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let focus = reader.read();
            if focus != StepTarget::Pending || Instant::now() > deadline {
                return focus;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn the_answer_arrives_without_waiting_for_it() {
        for (editing, focus) in [(true, StepTarget::Present), (false, StepTarget::Absent)] {
            let (release, held) = channel::<()>();
            let mut reader = reader(move || {
                let _ = held.recv();
                editing
            });
            assert_eq!(reader.read(), StepTarget::Pending);
            release.send(()).expect("the question waits");
            assert_eq!(settled(&mut reader), focus);
        }
    }

    #[test]
    fn one_press_waits_for_its_answer() {
        assert_eq!(reader(|| true).read_now(), StepTarget::Present);
        assert_eq!(reader(|| false).read_now(), StepTarget::Absent);
    }

    #[test]
    fn an_app_that_stays_silent_has_nothing_to_step() {
        let (_release, held) = channel::<()>();
        let mut reader = reader(move || held.recv().is_ok());
        assert_eq!(reader.read(), StepTarget::Pending);
        std::thread::sleep(ANSWER_TIMEOUT + Duration::from_millis(20));
        assert_eq!(reader.read(), StepTarget::Absent);
        // The question is still out, so a press does not wait for it again.
        let press = Instant::now();
        assert_eq!(reader.read_now(), StepTarget::Absent);
        assert!(press.elapsed() < ANSWER_TIMEOUT);
    }

    /// The wheel rests after its last event, so the answer to that event's
    /// question is picked up by the next roll, when it may be long out of date.
    #[test]
    fn an_answer_left_over_from_the_last_roll_is_not_believed() {
        let mut answers = vec![false, true];
        let mut reader = reader(move || answers.pop().unwrap_or(false));
        assert_eq!(reader.read(), StepTarget::Pending);
        std::thread::sleep(ANSWER_GRACE + Duration::from_millis(50));
        assert_eq!(reader.read(), StepTarget::Pending);
        assert_eq!(settled(&mut reader), StepTarget::Absent);
    }
}
