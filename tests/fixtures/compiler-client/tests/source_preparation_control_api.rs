//! Controlled preparation through the external client's single dotty dependency.
use dotty::core::{Definitions, Packages, SemanticStore, SourceId};
use dotty::{
    AnalysisCancelled, AnalysisControl, AnalysisError, CancellationToken, NameSourceError,
    SyntaxDiagnostic, parse_source,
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
fn controlled_binding_retry_keeps_typed_reports_and_source_rejection_never_becomes_cancellation() {
    let text = "class Café { val hidden: Int 0x } /* 😀 open";
    let source = SourceId::from_index(7);
    let mut store = SemanticStore::new();
    Definitions::bootstrap(&mut store);
    let original_name = store.names.intern("client-owned");
    let probe = Budget::new(usize::MAX);
    let parsed = parse_source(source, text, Default::default())
        .unwrap()
        .bind_controlled(&mut store.names, &probe)
        .unwrap();
    let reports = parsed.diagnostics.clone();
    assert!(matches!(reports[0], SyntaxDiagnostic::Lexer { .. }));
    assert!(matches!(reports[1], SyntaxDiagnostic::Parser(_)));
    let count = probe.calls.load(Ordering::Relaxed);
    for allowed in [0, count / 2, count - 1] {
        let before = store.checkpoint();
        assert!(matches!(
            parse_source(source, text, Default::default())
                .unwrap()
                .bind_controlled(&mut store.names, &Budget::new(allowed)),
            Err(AnalysisCancelled)
        ));
        assert_eq!(store.checkpoint(), before);
        assert_eq!(store.names.resolve(original_name), "client-owned");
        let retry = parse_source(source, text, Default::default())
            .unwrap()
            .bind_controlled(&mut store.names, &CancellationToken::new())
            .unwrap();
        assert_eq!(retry.diagnostics, reports);
        let Err(AnalysisError::Failed(NameSourceError::Syntax(failed))) = retry.name_controlled(
            "Café.scala",
            &mut store,
            &mut Packages::new(),
            &CancellationToken::new(),
        ) else {
            panic!("expected the original typed syntax findings")
        };
        assert_eq!(failed.diagnostics, reports);
        assert_eq!(failed.diagnostics[0].location().source(), source);
        assert_eq!(store.checkpoint(), before);
    }
}
