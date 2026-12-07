//! Ending a search that runs off the main thread once nothing wants what it finds, from
//! `docs/design.md`, sections "Find a file" and "Search in files". This module is in the edge
//! layer. The view that starts a search keeps the `Cancel`, and the search checks the `Token`
//! between files and holds the `git` process it runs there, so a cancel can kill it. `git
//! grep` may run a long time without a line to hand over, and only a kill stops it then.

use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// The two ends of a new search.
pub(crate) fn new() -> (Cancel, Token) {
    let state = Arc::new(State::default());
    (Cancel(Arc::clone(&state)), Token(state))
}

/// What the two ends share.
#[derive(Default)]
struct State {
    cancelled: AtomicBool,
    /// The process that the search runs now.
    child: Mutex<Option<Child>>,
}

impl State {
    fn child(&self) -> MutexGuard<'_, Option<Child>> {
        // A panic while the lock was held leaves an `Option<Child>`, which is still whole.
        self.child.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn kill(&self) {
        if let Some(child) = self.child().as_mut() {
            // The child may have ended already, and `Token::wait` reaps it either way.
            let _ = child.kill();
        }
    }
}

/// The end that the view keeps. Dropping it cancels the search and kills its process.
pub(crate) struct Cancel(Arc<State>);

impl Drop for Cancel {
    fn drop(&mut self) {
        self.0.cancelled.store(true, Ordering::Relaxed);
        self.0.kill();
    }
}

/// The end that the search checks.
pub(crate) struct Token(Arc<State>);

impl Token {
    /// Whether nothing wants what the search finds any more.
    pub(crate) fn is_cancelled(&self) -> bool {
        self.0.cancelled.load(Ordering::Relaxed)
    }

    /// Holds `child`, the process that the search runs now, where a cancel kills it. A search
    /// cancelled already kills it at once.
    pub(crate) fn hold(&self, child: Child) {
        let mut held = self.0.child();
        *held = Some(child);
        // The cancel sets the flag before it takes the lock, so it either finds the child
        // here or left the flag for this check.
        if self.is_cancelled() {
            drop(held);
            self.0.kill();
        }
    }

    /// Kills the held process, as when the search stops on its own.
    pub(crate) fn kill(&self) {
        self.0.kill();
    }

    /// Waits for the held process to end, and lets go of it.
    pub(crate) fn wait(&self) {
        let child = self.0.child().take();
        if let Some(mut child) = child {
            // The wait only reaps the child. Its exit status changes nothing for a search.
            let _ = child.wait();
        }
    }
}

#[cfg(all(test, unix))]
mod tests;
