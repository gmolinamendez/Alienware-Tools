//! The helper: the app's own program started to watch it. If the app dies, or
//! its fan loop hangs, while manual mode is held, the helper leaves manual mode
//! and ends. It takes orders only from the pipe it was started with, and never
//! writes unless the machine is in manual mode.

mod child;
mod parent;
mod wire;

pub(crate) use child::watch;
pub(crate) use parent::Guardian;
