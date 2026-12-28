//! What a running loop can be asked, and how it waits for it.

use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Instant;

use super::{FanPlan, StopRequest};

#[derive(Debug)]
pub(crate) enum Message {
    Stop(StopRequest),
    /// Follow these curves from now on.
    Plan(FanPlan),
    /// Leave manual mode for this power state and keep control on.
    PowerMode(usize),
}

impl From<StopRequest> for Message {
    fn from(request: StopRequest) -> Self {
        Self::Stop(request)
    }
}

/// The next message before `due`. A handle that is gone asks to stop. The
/// caller keeps `due`, so that messages cannot put off what follows it.
pub(super) fn next_before(messages: &Receiver<Message>, due: Instant) -> Option<Message> {
    match messages.recv_timeout(due.saturating_duration_since(Instant::now())) {
        Ok(message) => Some(message),
        Err(RecvTimeoutError::Disconnected) => Some(StopRequest::User.into()),
        Err(RecvTimeoutError::Timeout) => None,
    }
}
