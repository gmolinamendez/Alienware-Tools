use super::{DeviceId, LightAddress};

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LightingError {
    #[error("an effect chain needs at least one action")]
    EmptyChain,
    #[error("an effect chain holds at most 9 actions, got {0}")]
    ChainTooLong(usize),
    #[error("a power-button chain holds exactly 2 actions (AC, battery), got {0}")]
    PowerButtonChainLength(usize),
    #[error("the effect chain is not the one that was confirmed")]
    ChainNotConfirmed,
    #[error("{0:?} is not in the lighting inventory")]
    UnknownLight(LightAddress),
    #[error("{0:?} is not connected")]
    DeviceNotConnected(DeviceId),
}
