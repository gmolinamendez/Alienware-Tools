//! How often the hardware is asked and how long it may take. Measured on an
//! m16 R1: a full reading takes 473 to 604 ms (median 527), and a first run
//! 315 to 1457 ms. The limits below are chosen, not measured.

use std::time::Duration;

/// Time between two rounds of the fan loop.
pub const LOOP_INTERVAL: Duration = Duration::from_secs(1);
/// The longest the loop may go without a reading before it gives up control.
pub const MAX_READING_GAP: Duration = Duration::from_secs(12);
/// How long one run of a vendor tool may take.
pub const TOOL_TIMEOUT: Duration = Duration::from_secs(3);
/// How long the UI thread waits for control to end before sleep. Windows gives
/// little more. It goes on in the background.
pub const SLEEP_WAIT: Duration = Duration::from_millis(1500);
/// The same before the app exits, where nothing goes on afterwards: long enough
/// for the fans to be restored by a slow tool. Windows may still cut a sign-out
/// or shutdown short.
pub const QUIT_WAIT: Duration = Duration::from_secs(60);
