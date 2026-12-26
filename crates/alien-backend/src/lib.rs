//! Adapter between the UI and the external command-line tools.

mod process;

pub use process::{OutputStream, ProcessError, ProcessLimits, ProcessOutput, run_process};
