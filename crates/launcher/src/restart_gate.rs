//! Keeps an update from restarting Patina in the middle of work that must
//! finish: starting a game, or moving one to another drive. Such work passes
//! the gate; an update closes it, which waits for what is under way.

use std::sync::Arc;

use tokio::sync::{OwnedRwLockReadGuard, OwnedRwLockWriteGuard, RwLock};

use crate::error::{CommandError, CommandResult, ErrorCode};

#[derive(Default)]
pub struct RestartGate(Arc<RwLock<()>>);

/// Held by work until it is done. Never pass the gate twice for one piece of
/// work: the second time waits for an update that waits for the first.
pub type Work = OwnedRwLockReadGuard<()>;
/// Held by an update until Patina is replaced, or the update failed.
pub type Closed = OwnedRwLockWriteGuard<()>;

impl RestartGate {
    /// Refused from the moment an update wants to restart Patina.
    pub fn enter(&self) -> CommandResult<Work> {
        self.0
            .clone()
            .try_read_owned()
            .map_err(|_| CommandError::new(ErrorCode::Restarting, "Patina restarts for an update"))
    }

    /// For the end of something that began before: waits while it is closed.
    pub async fn enter_when_open(&self) -> Work {
        self.0.clone().read_owned().await
    }

    /// Lets nothing new begin, and returns once nothing is under way.
    pub async fn close(&self) -> Closed {
        self.0.clone().write_owned().await
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn a_restart_waits_for_work_and_lets_none_begin() {
        let gate = RestartGate::default();
        let (first, second) = (gate.enter().unwrap(), gate.enter().unwrap());
        let mut closing = Box::pin(gate.close());
        let wait = Duration::from_millis(20);
        assert!(tokio::time::timeout(wait, &mut closing).await.is_err());
        // Refused while the restart still waits, or it might wait for ever.
        assert_eq!(gate.enter().unwrap_err().code, ErrorCode::Restarting);
        drop(first);
        assert!(tokio::time::timeout(wait, &mut closing).await.is_err());
        drop(second);
        let closed = closing.await;
        assert!(gate.enter().is_err());
        // The update failed: everything goes on.
        drop(closed);
        assert!(gate.enter().is_ok());
    }

    #[tokio::test]
    async fn a_restart_that_gave_up_waiting_blocks_nothing() {
        let gate = RestartGate::default();
        let work = gate.enter().unwrap();
        let wait = Duration::from_millis(20);
        assert!(tokio::time::timeout(wait, gate.close()).await.is_err());
        assert!(gate.enter().is_ok());
        drop(work);
    }
}
