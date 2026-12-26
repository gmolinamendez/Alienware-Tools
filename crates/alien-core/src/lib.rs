//! Domain types shared by the backend adapter and the UI.

mod error;
mod units;

pub use error::UnitError;
pub use units::{Celsius, Percent, Rpm};
