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

#[test]
fn committed_named_source_survives_projection_cancellation_without_renaming() {
    let text = "class A(val seed: Int) { def value(): Int = seed }; trait Unsupported; class B";
    let make = |store: &mut SemanticStore| {
        parse_source(SourceId::from_index(7), text, Default::default())
            .unwrap()
            .bind(&mut store.names)
            .name("A.scala", store, &mut Packages::new())
            .unwrap()
    };
    let mut store = SemanticStore::new();
    let named = make(&mut store);
    let probe = Budget::new(usize::MAX);
    let prepared = dotty::ClassPreparation::from_named_controlled(named, &store, &probe).unwrap();
    assert!(matches!(prepared, dotty::ClassPreparation::Prepared { .. }));
    for allowed in 0..probe.calls.load(Ordering::Relaxed) {
        let mut store = SemanticStore::new();
        let named = make(&mut store);
        let syntax = named.syntax() as *const _;
        let before = store.checkpoint();
        let failure =
            dotty::ClassPreparation::from_named_controlled(named, &store, &Budget::new(allowed))
                .unwrap_err();
        assert_eq!(failure.error, AnalysisCancelled);
        assert!(std::ptr::eq(syntax, failure.named.syntax()));
        assert_eq!(store.checkpoint(), before);
        let dotty::ClassPreparation::Prepared { file, diagnostics } =
            dotty::ClassPreparation::from_named_controlled(
                *failure.named,
                &store,
                &CancellationToken::new(),
            )
            .unwrap()
        else {
            panic!()
        };
        assert!(std::ptr::eq(syntax, file.named().syntax()));
        let names = file
            .classes()
            .iter()
            .map(|class| {
                store
                    .names
                    .resolve(store.symbols.get(class.symbol).name.text())
            })
            .collect::<Vec<_>>();
        assert_eq!(names, ["A", "B"]);
        let [dotty::PreparationDiagnostic::Declaration(report)] = diagnostics.as_slice() else {
            panic!()
        };
        assert!(matches!(
            report.error,
            dotty::source_declarations::DeclarationError::Unsupported { .. }
        ));
        assert_eq!(report.error.source_id(), file.source());
        let range = report.location.unwrap().span().range();
        assert_eq!(
            &text[range.start() as usize..range.end() as usize],
            "trait Unsupported"
        );
        assert_eq!(store.checkpoint(), before);
    }
}
