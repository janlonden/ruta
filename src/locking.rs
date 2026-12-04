//! Locking a mutex that a thread may have left poisoned. This module is in the edge layer.

use std::sync::{Mutex, MutexGuard, PoisonError};

/// Locks `mutex`, also after a thread panicked while it held the lock. Each mutex of Ruta
/// guards a value that every change leaves whole, such as a map or a number, so the value is
/// still good, and a panic in one thread doesn't spread to the others.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
