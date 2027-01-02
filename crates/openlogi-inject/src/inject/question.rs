//! Asking another program something without waiting for it.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

/// A question that may block, asked on a thread of its own.
pub(super) struct Question<T> {
    requests: Sender<()>,
    answers: Receiver<Answer<T>>,
    /// When the question that is still out was asked. Another one would only
    /// queue behind it.
    asked_at: Option<Instant>,
}

/// What the other program said, and when.
pub(super) struct Answer<T> {
    pub(super) value: T,
    pub(super) at: Instant,
}

impl<T: Send + 'static> Question<T> {
    /// `prepare` runs on the new thread, so what it hands to the question it
    /// returns never has to leave that thread.
    pub(super) fn spawn<F: FnMut() -> T>(
        name: &str,
        prepare: impl FnOnce() -> F + Send + 'static,
    ) -> std::io::Result<Self> {
        let (requests, asked) = channel::<()>();
        let (reply, answers) = channel();
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || {
                let mut question = prepare();
                while asked.recv().is_ok() {
                    let value = question();
                    let at = Instant::now();
                    if reply.send(Answer { value, at }).is_err() {
                        break;
                    }
                }
            })?;
        Ok(Self {
            requests,
            answers,
            asked_at: None,
        })
    }

    /// Returns when the question that is now out was asked, which is earlier
    /// than this call if it had not been answered yet.
    pub(super) fn ask(&mut self) -> Instant {
        *self.asked_at.get_or_insert_with(|| {
            // A thread that is gone never answers, which callers handle anyway.
            let _ = self.requests.send(());
            Instant::now()
        })
    }

    /// The answer to the question that is out, if it comes within `wait`.
    pub(super) fn answer(&mut self, wait: Duration) -> Option<Answer<T>> {
        let answer = self.answers.recv_timeout(wait).ok()?;
        self.asked_at = None;
        Some(answer)
    }
}
