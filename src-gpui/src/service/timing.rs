//! How often the hardware is asked and how long it may take. None of these
//! were measured on hardware.

use std::time::Duration;

/// Time between two rounds of the fan loop.
pub const LOOP_INTERVAL: Duration = Duration::from_secs(1);
/// The longest the loop may go without a reading before it gives up control.
pub const MAX_READING_GAP: Duration = Duration::from_secs(12);
/// How long one run of a vendor tool may take.
pub const TOOL_TIMEOUT: Duration = Duration::from_secs(3);
