//! Telling a long read of the index that nobody wants its answer any more.
//!
//! The unlinked mentions and a search run on the background executor. A
//! newer one (another note opened, "Show more context" toggled, a new
//! query typed) used to leave the older running to the end, its result
//! thrown away on arrival: reads overlapped for as long as that went on,
//! and a change to the index waited behind them. Now each scan holds a
//! [`Ticket`] and looks at it between files, so it stops as soon as it is
//! superseded or the pane that asked for it is gone.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Weak};

/// The owner's count of the scans it started: the pane, or the workspace
/// for the open note's mentions. Dropping it supersedes every ticket.
#[derive(Debug, Default)]
pub struct Generation(Arc<AtomicU64>);

impl Generation {
    /// A ticket for a new scan, superseding every earlier one.
    pub fn next(&self) -> Ticket {
        let mine = self.0.fetch_add(1, Ordering::Relaxed) + 1;
        Ticket {
            owner: Some(Arc::downgrade(&self.0)),
            mine,
        }
    }

    /// Supersedes every scan started so far, with no new one.
    pub fn stop(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

/// One scan's place in its owner's count.
#[derive(Debug, Clone)]
pub struct Ticket {
    /// `None` for a scan nobody supersedes.
    owner: Option<Weak<AtomicU64>>,
    mine: u64,
}

impl Ticket {
    /// A scan that runs to its end: a test's, or a caller that waits for it.
    pub fn never() -> Ticket {
        Ticket {
            owner: None,
            mine: 0,
        }
    }

    /// Whether a newer scan has started, the owner stopped this one or the
    /// owner is gone.
    pub fn superseded(&self) -> bool {
        match &self.owner {
            None => false,
            Some(owner) => owner
                .upgrade()
                .is_none_or(|count| count.load(Ordering::Relaxed) != self.mine),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_newer_ticket_a_stop_and_a_dropped_owner_each_supersede() {
        let owner = Generation::default();
        let first = owner.next();
        assert!(!first.superseded());
        let second = owner.next();
        assert!(first.superseded());
        assert!(!second.superseded());
        owner.stop();
        assert!(second.superseded());
        let third = owner.next();
        drop(owner);
        assert!(third.superseded());
        assert!(!Ticket::never().superseded());
    }
}
