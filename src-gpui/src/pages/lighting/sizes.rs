//! Layout sizes used by the Lighting page only (design section 4.3).

use gpui_kit::{Pixels, px};

pub const HEADER_HEIGHT: Pixels = px(40.);
/// Below this window width the inspector moves under the main area.
pub const STACKED_BELOW: Pixels = px(1280.);
pub const RAIL_NARROW: Pixels = px(200.);
pub const RAIL: Pixels = px(220.);
pub const RAIL_WIDE: Pixels = px(280.);
pub const INSPECTOR: Pixels = px(300.);
pub const INSPECTOR_WIDE: Pixels = px(360.);
pub const STRIP: Pixels = px(212.);
pub const STRIP_WIDE: Pixels = px(288.);
pub const LIGHT_CELL: Pixels = px(96.);
pub const CELL_GAP: Pixels = px(2.);
pub const SELECT_WIDTH: Pixels = px(160.);
/// Fits "Action 9 of 9: Spectrum".
pub const ACTION_MENU_WIDTH: Pixels = px(240.);
pub const SELECTED_BAR: Pixels = px(2.);
/// Room for the no-device message above its button.
pub const MESSAGE_HEIGHT: Pixels = px(160.);
