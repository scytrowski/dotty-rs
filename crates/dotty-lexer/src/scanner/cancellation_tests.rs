use super::*;
use dotty_core::{AnalysisCancelled, AnalysisControl, AnalysisError};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
struct Budget {
    allowed: usize,
    calls: AtomicUsize,
}
impl AnalysisControl for Budget {
    fn check(&self) -> Result<(), AnalysisCancelled> {
        if self.calls.fetch_add(1, Ordering::Relaxed) < self.allowed {
            Ok(())
        } else {
            Err(AnalysisCancelled)
        }
    }
}
fn budget(allowed: usize) -> Arc<Budget> {
    Arc::new(Budget {
        allowed,
        calls: AtomicUsize::new(0),
    })
}
#[test]
fn scanner_construction_cancels_raw_layout_and_publication_without_partial_results() {
    for text in [
        "",
        "class Café:\r\n  val x: Int 0x\r\n  def f() =\r\n    if true then 7 else 0\r\nend Café",
        "/* 😀 */ val x = s\"$name ${f(7)}\" /* unclosed",
        "val xml = <a>{x}</a>",
    ] {
        let expected = ContextualScanner::new(text).unwrap();
        let policy = budget(usize::MAX);
        let actual = ContextualScanner::new_controlled(text, policy.clone()).unwrap();
        assert_eq!(actual.tokens(), expected.tokens());
        assert_eq!(actual.diagnostics(), expected.diagnostics());
        let count = policy.calls.load(Ordering::Relaxed);
        for allowed in 0..count {
            assert!(
                matches!(
                    ContextualScanner::new_controlled(text, budget(allowed)),
                    Err(AnalysisError::Cancelled(AnalysisCancelled))
                ),
                "budget={allowed}"
            );
        }
        let retry = ContextualScanner::new_controlled(text, budget(usize::MAX)).unwrap();
        assert_eq!(retry.tokens(), expected.tokens());
        assert_eq!(retry.diagnostics(), expected.diagnostics());
    }
}
