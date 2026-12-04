//! Controlled recovery classification through the external client's single dependency.
use dotty::core::{NameInterner, SourceId};
use dotty::{
    AnalysisCancelled, AnalysisControl, CancellationToken, SyntaxDiagnostic, parse_source,
};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Budget {
    allowed: usize,
    calls: AtomicUsize,
}
impl Budget {
    fn new(allowed: usize) -> Self {
        Self {
            allowed,
            calls: AtomicUsize::new(0),
        }
    }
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

#[test]
fn controlled_admission_keeps_eligibility_and_original_typed_reports_separate_from_interruption() {
    let source = SourceId::from_index(7);
    for (text, expected) in [
        ("", false),
        ("class C { def good(): Int = 40 }", false),
        (
            "class Café {\r\n def editing(): Int = /* 😀 */ only(7,\r\n def good(): Int = 40\r\n}",
            true,
        ),
        (
            "class C { val n: Int 1; def editing(): Int = only( }",
            false,
        ),
        ("class C { def editing(): Int = only( } /*", false),
    ] {
        let mut names = NameInterner::new();
        let parsed = parse_source(source, text, Default::default())
            .unwrap()
            .bind(&mut names);
        let syntax = format!("{:?}", parsed.syntax);
        let reports = parsed.diagnostics.clone();
        let probe = Budget::new(usize::MAX);
        assert_eq!(
            parsed.supports_call_recovery_controlled(&probe),
            Ok(expected)
        );
        assert_eq!(parsed.supports_call_recovery(), expected);
        for allowed in 0..probe.calls.load(Ordering::Relaxed) {
            assert_eq!(
                parsed.supports_call_recovery_controlled(&Budget::new(allowed)),
                Err(AnalysisCancelled)
            );
            assert_eq!(parsed.diagnostics, reports);
            assert_eq!(format!("{:?}", parsed.syntax), syntax);
            assert_eq!(
                parsed.supports_call_recovery_controlled(&CancellationToken::new()),
                Ok(expected)
            );
        }
        if expected {
            assert!(!reports.is_empty());
            assert!(
                reports
                    .iter()
                    .all(|d| matches!(d, SyntaxDiagnostic::Parser(_)))
            );
            assert!(reports.iter().all(|d| d.location().source() == source));
        }
    }
}
