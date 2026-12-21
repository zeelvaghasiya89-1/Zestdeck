use crate::error::{ProtocolError, TransferError};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Pure, side-effect-free transfer lifecycle states.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TransferState {
    Idle,
    Discovering,
    Handshaking,
    AwaitingApproval,
    Streaming,
    Verifying,
    Committed,
    Paused,
    Failed(TransferError),
}

impl fmt::Display for TransferState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Idle => f.write_str("Idle"),
            Self::Discovering => f.write_str("Discovering"),
            Self::Handshaking => f.write_str("Handshaking"),
            Self::AwaitingApproval => f.write_str("AwaitingApproval"),
            Self::Streaming => f.write_str("Streaming"),
            Self::Verifying => f.write_str("Verifying"),
            Self::Committed => f.write_str("Committed"),
            Self::Paused => f.write_str("Paused"),
            Self::Failed(err) => write!(f, "Failed({err})"),
        }
    }
}

/// Events driving the transfer state machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferEvent {
    StartDiscovery,
    PeerSelected,
    HandshakeComplete,
    Approved,
    AllChunksTransferred,
    VerificationPassed,
    Pause,
    Resume,
    Fail(TransferError),
    Reset,
}

impl fmt::Display for TransferEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StartDiscovery => f.write_str("StartDiscovery"),
            Self::PeerSelected => f.write_str("PeerSelected"),
            Self::HandshakeComplete => f.write_str("HandshakeComplete"),
            Self::Approved => f.write_str("Approved"),
            Self::AllChunksTransferred => f.write_str("AllChunksTransferred"),
            Self::VerificationPassed => f.write_str("VerificationPassed"),
            Self::Pause => f.write_str("Pause"),
            Self::Resume => f.write_str("Resume"),
            Self::Fail(_) => f.write_str("Fail"),
            Self::Reset => f.write_str("Reset"),
        }
    }
}

impl TransferState {
    /// Whether the state is terminal (`Committed` or `Failed`).
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        matches!(self, Self::Committed | Self::Failed(_))
    }

    /// Apply an event and return the next valid state or `IllegalTransition`.
    pub fn transition(&self, event: TransferEvent) -> Result<Self, ProtocolError> {
        match (self, &event) {
            (Self::Idle, TransferEvent::StartDiscovery) => Ok(Self::Discovering),
            (Self::Idle | Self::Discovering, TransferEvent::PeerSelected) => Ok(Self::Handshaking),
            (Self::Handshaking, TransferEvent::HandshakeComplete) => Ok(Self::AwaitingApproval),
            (Self::AwaitingApproval, TransferEvent::Approved) => Ok(Self::Streaming),
            (Self::Streaming, TransferEvent::AllChunksTransferred) => Ok(Self::Verifying),
            (Self::Streaming, TransferEvent::Pause) => Ok(Self::Paused),
            (Self::Paused, TransferEvent::Resume) => Ok(Self::Streaming),
            (Self::Verifying, TransferEvent::VerificationPassed) => Ok(Self::Committed),
            (state, TransferEvent::Fail(err)) if !state.is_terminal() => {
                Ok(Self::Failed(err.clone()))
            }
            (Self::Committed | Self::Failed(_), TransferEvent::Reset) => Ok(Self::Idle),
            _ => Err(ProtocolError::IllegalTransition {
                from: self.to_string(),
                event: event.to_string(),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn happy_path_lifecycle() {
        let mut s = TransferState::Idle;
        s = s.transition(TransferEvent::StartDiscovery).expect("ok");
        s = s.transition(TransferEvent::PeerSelected).expect("ok");
        s = s.transition(TransferEvent::HandshakeComplete).expect("ok");
        s = s.transition(TransferEvent::Approved).expect("ok");
        s = s.transition(TransferEvent::Pause).expect("ok");
        s = s.transition(TransferEvent::Resume).expect("ok");
        s = s.transition(TransferEvent::AllChunksTransferred).expect("ok");
        s = s.transition(TransferEvent::VerificationPassed).expect("ok");
        assert_eq!(s, TransferState::Committed);
        assert!(s.is_terminal());
    }

    #[test]
    fn illegal_transition_rejected() {
        let s = TransferState::Idle;
        assert!(s.transition(TransferEvent::Approved).is_err());

        let done = TransferState::Committed;
        assert!(done
            .transition(TransferEvent::Fail(TransferError::Cancelled))
            .is_err());
    }
}
