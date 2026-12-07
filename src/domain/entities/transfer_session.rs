//! One transfer of a package to the destination (`SPEC.md` §10, `ARCHITECTURE.md` §10).

use super::migration_job::JobId;
use crate::domain::errors::TransferError;

/// How the package travels. The Transfer Configuration mockup groups `SPEC.md` §10's
/// External SSD with USB storage, and Network Drive with NAS.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransferMethod {
    RemovableStorage,
    Lan,
    WiFi,
    DirectPcToPc,
    NetworkShare,
    Cloud,
}

impl TransferMethod {
    /// Every method except carrying a drive sends data over a network link.
    pub const fn is_network(self) -> bool {
        !matches!(self, TransferMethod::RemovableStorage)
    }
}

/// Protection of the channel a transfer uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ChannelSecurity {
    AuthenticatedEncrypted,
    Unprotected,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TransferState {
    InProgress,
    Paused,
    /// Stopped by a fault, such as a lost connection. Continues only through recovery,
    /// which revalidates the destination first (`SECURITY.md` §14).
    Interrupted,
    /// All bytes arrived; integrity not yet checked.
    Transferred,
    /// All bytes arrived and passed the integrity check.
    Verified,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferSession {
    id: String,
    job: JobId,
    method: TransferMethod,
    total_bytes: u64,
    transferred_bytes: u64,
    state: TransferState,
}

impl TransferSession {
    /// Starts a transfer. Network methods need an authenticated, encrypted channel
    /// (`SECURITY.md` §6.2).
    pub fn new(
        id: impl Into<String>,
        job: JobId,
        method: TransferMethod,
        channel: ChannelSecurity,
        total_bytes: u64,
    ) -> Result<Self, TransferError> {
        if method.is_network() && channel != ChannelSecurity::AuthenticatedEncrypted {
            return Err(TransferError::InsecureChannel(method));
        }
        Ok(Self {
            id: id.into(),
            job,
            method,
            total_bytes,
            transferred_bytes: 0,
            state: TransferState::InProgress,
        })
    }

    /// Adds bytes received. Never more than the declared total.
    pub fn record_progress(&mut self, bytes: u64) -> Result<(), TransferError> {
        self.require(TransferState::InProgress)?;
        let total = self
            .transferred_bytes
            .checked_add(bytes)
            .filter(|t| *t <= self.total_bytes)
            .ok_or(TransferError::MoreThanDeclared)?;
        self.transferred_bytes = total;
        Ok(())
    }

    pub fn pause(&mut self) -> Result<(), TransferError> {
        self.require(TransferState::InProgress)?;
        self.state = TransferState::Paused;
        Ok(())
    }

    /// Resumes a paused transfer. An interrupted one is refused: it goes through
    /// recovery, never resumed automatically (`SECURITY.md` §14).
    pub fn resume(&mut self) -> Result<(), TransferError> {
        self.require(TransferState::Paused)?;
        self.state = TransferState::InProgress;
        Ok(())
    }

    pub fn interrupt(&mut self) -> Result<(), TransferError> {
        self.require(TransferState::InProgress)?;
        self.state = TransferState::Interrupted;
        Ok(())
    }

    /// Marks the transfer complete once every declared byte arrived.
    pub fn finish(&mut self) -> Result<(), TransferError> {
        self.require(TransferState::InProgress)?;
        if self.transferred_bytes != self.total_bytes {
            return Err(TransferError::Incomplete {
                transferred: self.transferred_bytes,
                total: self.total_bytes,
            });
        }
        self.state = TransferState::Transferred;
        Ok(())
    }

    /// Records the integrity check of a finished transfer (`SPEC.md` §10).
    pub fn record_integrity(&mut self, passed: bool) -> Result<(), TransferError> {
        self.require(TransferState::Transferred)?;
        self.state = if passed {
            TransferState::Verified
        } else {
            TransferState::Failed
        };
        Ok(())
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn job(&self) -> &JobId {
        &self.job
    }

    pub fn method(&self) -> TransferMethod {
        self.method
    }

    pub fn state(&self) -> TransferState {
        self.state
    }

    /// Bytes received and bytes declared.
    pub fn progress(&self) -> (u64, u64) {
        (self.transferred_bytes, self.total_bytes)
    }

    fn require(&self, expected: TransferState) -> Result<(), TransferError> {
        if self.state == expected {
            Ok(())
        } else {
            Err(TransferError::WrongState(self.state))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ChannelSecurity::*;
    use TransferMethod::*;

    fn session(method: TransferMethod, total: u64) -> TransferSession {
        TransferSession::new(
            "t1",
            JobId::new("MX-1").expect("valid id"),
            method,
            AuthenticatedEncrypted,
            total,
        )
        .expect("secure channel")
    }

    #[test]
    fn network_transfer_needs_secure_channel() {
        let job = || JobId::new("MX-1").expect("valid id");
        for method in [Lan, WiFi, DirectPcToPc, NetworkShare, Cloud] {
            assert_eq!(
                TransferSession::new("t", job(), method, Unprotected, 1),
                Err(TransferError::InsecureChannel(method))
            );
        }
        assert!(TransferSession::new("t", job(), RemovableStorage, Unprotected, 1).is_ok());
    }

    #[test]
    fn transfer_must_be_complete_then_verified() {
        let mut t = session(Lan, 100);
        t.record_progress(60).expect("in progress");
        assert_eq!(
            t.finish(),
            Err(TransferError::Incomplete {
                transferred: 60,
                total: 100
            })
        );
        assert_eq!(t.record_progress(41), Err(TransferError::MoreThanDeclared));
        assert_eq!(
            t.record_progress(u64::MAX),
            Err(TransferError::MoreThanDeclared)
        );
        t.record_progress(40).expect("in progress");
        t.finish().expect("all bytes");
        assert_eq!(t.state(), TransferState::Transferred);
        t.record_integrity(true).expect("transferred");
        assert_eq!(t.state(), TransferState::Verified);

        let mut bad = session(RemovableStorage, 0);
        bad.finish().expect("nothing to send");
        bad.record_integrity(false).expect("transferred");
        assert_eq!(bad.state(), TransferState::Failed);
    }

    #[test]
    fn interrupted_transfer_is_not_resumed() {
        let mut t = session(WiFi, 10);
        t.pause().expect("in progress");
        assert_eq!(
            t.record_progress(1),
            Err(TransferError::WrongState(TransferState::Paused))
        );
        t.resume().expect("paused");
        t.interrupt().expect("in progress");
        assert_eq!(
            t.resume(),
            Err(TransferError::WrongState(TransferState::Interrupted))
        );
        assert_eq!(t.state(), TransferState::Interrupted);
    }

    #[test]
    fn integrity_only_after_transfer() {
        let mut t = session(Lan, 10);
        assert_eq!(
            t.record_integrity(true),
            Err(TransferError::WrongState(TransferState::InProgress))
        );
    }
}
