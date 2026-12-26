//! Read-only adapter between the UI and the external command-line tools.
//!
//! [`MockBackend`] is the default. [`CliBackend`] has to be chosen explicitly.

mod backend;
mod cli;
mod mock;
mod process;

pub use backend::{BackendError, ReadBackend};
pub use cli::CliBackend;
pub use mock::{MockBackend, MockScenario};
pub use process::{OutputStream, ProcessError, ProcessLimits};
pub(crate) use process::{ProcessOutput, ProcessRunner};
