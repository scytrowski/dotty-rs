//! Cooperative cancellation shared by compiler operations and their callers.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

/// A caller-requested interruption, independent of source-language diagnostics.
/// A cancelled operation documents which earlier commits remain and which
/// in-progress mutations it restores. Cancellation supplies no source location.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnalysisCancelled;

impl fmt::Display for AnalysisCancelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("analysis cancelled")
    }
}

impl std::error::Error for AnalysisCancelled {}

/// Nonblocking, thread-safe cancellation policy polled at cooperative checkpoints.
///
/// Implementations must return `Err` permanently after first reporting cancellation.
/// Checks must be inexpensive, nonblocking and must not panic. A custom policy may
/// implement a work budget or deterministic test scheduling. Poll counts and wall
/// clock latency between polls are not stable API guarantees. Compiler operations
/// do not interrupt a blocking external resolver or caller callback.
pub trait AnalysisControl: Send + Sync {
    /// Observes whether this analysis should stop at the current checkpoint.
    fn check(&self) -> Result<(), AnalysisCancelled>;
}

/// An idempotent cancellation signal, normally shared through `Arc`.
///
/// A token belongs to one analysis, cannot be reset, and does not synchronize
/// unrelated data. Create a fresh token for a retry or a new document revision.
/// Cancellation is cooperative: its effect is observed at the next checkpoint.
///
/// ```
/// use std::sync::Arc;
/// use dotty_core::{AnalysisCancelled, AnalysisControl, CancellationToken};
/// let token = Arc::new(CancellationToken::new());
/// let worker = Arc::clone(&token);
/// assert_eq!(worker.check(), Ok(()));
/// token.cancel();
/// assert_eq!(worker.check(), Err(AnalysisCancelled));
/// assert_eq!(CancellationToken::new().check(), Ok(()));
/// ```
#[derive(Debug, Default)]
pub struct CancellationToken {
    cancelled: AtomicBool,
}

impl CancellationToken {
    /// Creates an uncancelled signal for one analysis.
    pub fn new() -> Self {
        Self::default()
    }

    /// Permanently requests cancellation. Repeated calls have the same effect.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl AnalysisControl for CancellationToken {
    fn check(&self) -> Result<(), AnalysisCancelled> {
        if self.cancelled.load(Ordering::Relaxed) {
            Err(AnalysisCancelled)
        } else {
            Ok(())
        }
    }
}

/// A controlled operation either stopped or retained its original typed failure.
/// The cancellation branch is operational control flow, not a program diagnostic.
/// Successful values use the enclosing `Result`'s `Ok` branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnalysisError<E> {
    /// The caller stopped the analysis; inspect the operation's rollback contract.
    Cancelled(AnalysisCancelled),
    /// The original typed error from the operation, without string conversion.
    Failed(E),
}

impl<E: fmt::Display> fmt::Display for AnalysisError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled(error) => error.fmt(f),
            Self::Failed(error) => error.fmt(f),
        }
    }
}

impl<E: std::error::Error + 'static> std::error::Error for AnalysisError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Cancelled(error) => Some(error),
            Self::Failed(error) => Some(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancellation_is_shared_monotonic_and_independent_from_a_fresh_analysis() {
        let token = std::sync::Arc::new(CancellationToken::new());
        let worker = token.clone();
        std::thread::spawn(move || {
            assert_eq!(worker.check(), Ok(()));
            worker.cancel();
            worker.cancel();
        })
        .join()
        .unwrap();
        assert_eq!(token.check(), Err(AnalysisCancelled));
        assert_eq!(CancellationToken::new().check(), Ok(()));
    }

    #[test]
    fn failed_operations_keep_the_original_payload_separate_from_cancellation() {
        let failure = AnalysisError::Failed((7, "original payload"));
        assert_eq!(failure, AnalysisError::Failed((7, "original payload")));
        assert_ne!(failure, AnalysisError::Cancelled(AnalysisCancelled));
    }
}
