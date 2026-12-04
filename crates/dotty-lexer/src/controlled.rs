//! Operational control for raw scanning; source diagnostics remain lexical data.
use crate::{LexerDiagnostic, RawItem, RawLexer, RawLexerError};
use dotty_core::{AnalysisCancelled, AnalysisControl, AnalysisError};
use std::{cell::Cell, fmt, sync::Arc};

pub(crate) struct LexerControl {
    policy: Arc<dyn AnalysisControl>,
    next_offset: Cell<u32>,
    cancelled: Cell<bool>,
}
impl fmt::Debug for LexerControl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LexerControl")
            .field("cancelled", &self.cancelled.get())
            .finish_non_exhaustive()
    }
}
impl LexerControl {
    pub(crate) fn new(policy: Arc<dyn AnalysisControl>) -> Self {
        Self {
            policy,
            next_offset: Cell::new(0),
            cancelled: Cell::new(false),
        }
    }
    pub(crate) fn check(&self, offset: u32, force: bool) -> Result<(), RawLexerError> {
        if self.cancelled.get() {
            return Err(RawLexerError::AnalysisCancelled);
        }
        if force || offset >= self.next_offset.get() {
            if self.policy.check().is_err() {
                self.cancelled.set(true);
                return Err(RawLexerError::AnalysisCancelled);
            }
            // Avoid an atomic/virtual call for every scalar of a large token.
            // This stride is an implementation detail, not a latency contract.
            self.next_offset.set(offset.saturating_add(256));
        }
        Ok(())
    }
}

/// A raw lexer that observes a shared cooperative analysis control.
///
/// Checks occur around raw items and within long lexical runs (comments,
/// identifiers, operators, numbers and strings). Cancellation is sticky and
/// distinct from malformed-source diagnostics or the original fatal errors.
/// An interrupted item is not returned. Earlier items/diagnostics can remain,
/// but do not publish them as a completed scan; discard this driver and restart
/// from the original text with a fresh control. No rollback/resume of a partly
/// scanned item or wall-clock cancellation deadline is promised.
pub struct ControlledRawLexer<'source> {
    inner: RawLexer<'source>,
}
impl<'source> RawLexer<'source> {
    /// Enables shared cooperative control for this raw stream. Use a fresh
    /// driver for a complete-file scan or after interruption; enabling control
    /// on a partly consumed stream does not restore already consumed items.
    pub fn controlled(self, control: Arc<dyn AnalysisControl>) -> ControlledRawLexer<'source> {
        ControlledRawLexer {
            inner: self.with_analysis_control(control),
        }
    }
}
impl ControlledRawLexer<'_> {
    /// Scans one item, separating operational cancellation from a fatal raw
    /// error. Recoverable lexical issues stay in [`Self::diagnostics`]. After
    /// interruption every subsequent call returns cancellation too.
    #[allow(clippy::should_implement_trait)]
    pub fn next(&mut self) -> Result<Option<RawItem>, AnalysisError<RawLexerError>> {
        self.inner.next().map_err(classify)
    }
    /// Borrows issues observed so far, possibly from an interrupted item. These
    /// are partial evidence; cancellation does not certify a complete scan.
    pub fn diagnostics(&self) -> &[LexerDiagnostic] {
        self.inner.diagnostics()
    }
}

pub(crate) fn check(control: Option<&dyn AnalysisControl>) -> Result<(), RawLexerError> {
    control.map_or(Ok(()), |control| {
        control
            .check()
            .map_err(|_| RawLexerError::AnalysisCancelled)
    })
}

pub(crate) fn classify(error: RawLexerError) -> AnalysisError<RawLexerError> {
    match error {
        RawLexerError::AnalysisCancelled => AnalysisError::Cancelled(AnalysisCancelled),
        error => AnalysisError::Failed(error),
    }
}
