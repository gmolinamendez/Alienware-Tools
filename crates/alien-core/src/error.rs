/// A value that cannot be represented by the unit it was meant for.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum UnitError {
    #[error("percent must be between 0 and 100, got {0}")]
    PercentOutOfRange(u8),
    #[error("temperature must be finite and not below absolute zero, got {0}")]
    InvalidTemperature(f32),
}
