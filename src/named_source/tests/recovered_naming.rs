use super::*;
use crate::{AnalysisCancelled, AnalysisControl, AnalysisError, CancellationToken};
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
const TEXT: &str = "class Café {\r\n def one(): Int = /* 😀 */ take(1,\r\n def two(): Int = add(7)(\r\n def good(): Int = 40\r\n}";
fn bound(text: &str, store: &mut SemanticStore) -> ParsedSource<SyntaxDiagnostic> {
    crate::parse_source(SourceId::from_index(7), text, Default::default())
        .unwrap()
        .bind(&mut store.names)
}
#[test]
fn admitted_naming_keeps_typed_provenance_and_marks_bodies_before_exposing_the_index() {
    let mut store = SemanticStore::new();
    let parsed = bound(TEXT, &mut store);
    let expected = parsed.diagnostics.clone();
    let provenance = parsed.call_body_recovery().unwrap();
    let named = parsed
        .name_recovering_calls_controlled(
            "Café.scala",
            &mut store,
            &mut Packages::new(),
            &CancellationToken::new(),
        )
        .unwrap();
    assert_eq!(named.syntax_diagnostics(), expected);
    assert_eq!(named.recovery.len(), 2);
    for (record, original) in named.recovery.iter().zip(provenance) {
        let symbol = named
            .index()
            .symbol_at(named.source(), original.method)
            .unwrap();
        assert_eq!(
            record.declaration,
            crate::source_declarations::Declaration {
                symbol,
                tree: original.method
            }
        );
        assert!(named.index().body_is_unavailable(symbol));
        assert_eq!(&*record.applications, original.applications);
        assert_eq!(
            &*record.diagnostics,
            original
                .diagnostics
                .iter()
                .map(|&i| SyntaxDiagnostic::Parser(named.syntax.diagnostics[i].clone()))
                .collect::<Vec<_>>()
        );
    }
    let good = named
        .syntax
        .ast
        .iter()
        .find_map(|(tree, node)| match &node.kind {
            TreeKind::DefDef(def) if store.names.resolve(def.name.as_name().text()) == "good" => {
                Some(tree)
            }
            _ => None,
        })
        .unwrap();
    assert!(
        !named
            .index()
            .body_is_unavailable(named.index().symbol_at(named.source(), good).unwrap())
    );
}
#[test]
fn every_precommit_checkpoint_preserves_prior_units_and_allows_naming_retry() {
    let mut store = SemanticStore::new();
    let probe = Budget::new(usize::MAX);
    let mut packages = Packages::new();
    let _earlier =
        crate::parse_source(SourceId::from_index(1), "class Earlier", Default::default())
            .unwrap()
            .bind(&mut store.names)
            .name("Earlier.scala", &mut store, &mut packages)
            .unwrap();
    let _named = bound(TEXT, &mut store)
        .name_recovering_calls_controlled("C.scala", &mut store, &mut packages, &probe)
        .unwrap();
    for allowed in 0..probe.calls.load(Ordering::Relaxed) {
        let mut store = SemanticStore::new();
        let mut packages = Packages::new();
        let earlier =
            crate::parse_source(SourceId::from_index(1), "class Earlier", Default::default())
                .unwrap()
                .bind(&mut store.names)
                .name("Earlier.scala", &mut store, &mut packages)
                .unwrap();
        let earlier_index = format!("{:?}", earlier.index());
        let parsed = bound(TEXT, &mut store);
        let checkpoint = store.checkpoint();
        let mark = packages.mark();
        let data = format!("{:?};{:?}", store.symbols, store.scopes);
        assert!(matches!(
            parsed.name_recovering_calls_controlled(
                "C.scala",
                &mut store,
                &mut packages,
                &Budget::new(allowed)
            ),
            Err(AnalysisError::Cancelled(AnalysisCancelled))
        ));
        assert_eq!(store.checkpoint(), checkpoint);
        assert_eq!(packages.mark(), mark);
        assert_eq!(format!("{:?};{:?}", store.symbols, store.scopes), data);
        assert_eq!(format!("{:?}", earlier.index()), earlier_index);
        let retry = bound(TEXT, &mut store)
            .name_recovering_calls_controlled(
                "C.scala",
                &mut store,
                &mut packages,
                &CancellationToken::new(),
            )
            .unwrap();
        assert_eq!(retry.recovery.len(), 2);
    }
}
#[test]
fn unrelated_syntax_is_rejected_with_the_original_parse_and_clean_naming_stays_clean() {
    for text in [
        "class C { val hidden: Int 1; def bad(): Int = take( }",
        "class C { def bad(): Int = take( } /*",
    ] {
        let mut store = SemanticStore::new();
        let parsed = bound(text, &mut store);
        let reports = parsed.diagnostics.clone();
        let before = store.checkpoint();
        let Err(AnalysisError::Failed(RecoveredNameSourceError {
            error: NameSourceError::Syntax(parsed),
            syntax_diagnostics,
        })) = parsed.name_recovering_calls_controlled(
            "C.scala",
            &mut store,
            &mut Packages::new(),
            &CancellationToken::new(),
        )
        else {
            panic!()
        };
        assert_eq!(parsed.diagnostics, reports);
        assert!(syntax_diagnostics.is_empty());
        assert_eq!(store.checkpoint(), before);
    }
    let mut store = SemanticStore::new();
    let named = bound("class C { def value(): Int = 7 }", &mut store)
        .name_recovering_calls_controlled(
            "C.scala",
            &mut store,
            &mut Packages::new(),
            &CancellationToken::new(),
        )
        .unwrap();
    assert!(named.syntax_diagnostics().is_empty());
    assert!(named.recovery.is_empty());
}

#[test]
fn a_naming_rejection_preserves_the_original_syntax_findings_and_rolls_back() {
    let mut store = SemanticStore::new();
    let parsed = bound(
        "class C { private[Missing] def editing(): Int = take( }",
        &mut store,
    );
    assert!(parsed.supports_call_recovery());
    let reports = parsed.diagnostics.clone();
    let before = store.checkpoint();
    let Err(AnalysisError::Failed(failure)) = parsed.name_recovering_calls_controlled(
        "C.scala",
        &mut store,
        &mut Packages::new(),
        &CancellationToken::new(),
    ) else {
        panic!()
    };
    assert_eq!(failure.syntax_diagnostics, reports);
    let NameSourceError::Namer {
        source,
        error:
            crate::namer::NamerError::InvalidVisibilityQualifier {
                qualifier,
                protected,
                position,
                ..
            },
    } = failure.error
    else {
        panic!("expected the recovered namer's original structural error")
    };
    assert_eq!(source, SourceId::from_index(7));
    assert_eq!(store.names.resolve(qualifier.text()), "Missing");
    assert!(!protected);
    assert_eq!(position.unwrap().source(), source);
    assert_eq!(store.checkpoint(), before);
}

#[test]
fn every_projection_checkpoint_retains_recovery_provenance_for_same_session_retry() {
    let mut store = SemanticStore::new();
    let named = bound(TEXT, &mut store)
        .name_recovering_calls_controlled(
            "C.scala",
            &mut store,
            &mut Packages::new(),
            &CancellationToken::new(),
        )
        .unwrap();
    let probe = Budget::new(usize::MAX);
    let complete = named.project_classes_controlled(&store, &probe).unwrap();
    assert_eq!(complete.file.recovered_bodies().len(), 2);
    for allowed in 0..probe.calls.load(Ordering::Relaxed) {
        let mut store = SemanticStore::new();
        let named = bound(TEXT, &mut store)
            .name_recovering_calls_controlled(
                "C.scala",
                &mut store,
                &mut Packages::new(),
                &CancellationToken::new(),
            )
            .unwrap();
        let reports = named.syntax_diagnostics().to_vec();
        let records = named.recovery.clone();
        let syntax = Arc::clone(&named.syntax);
        let before = format!("{:?};{:?};{:?}", named.index(), store.symbols, store.scopes);
        let failure = named
            .project_classes_controlled(&store, &Budget::new(allowed))
            .unwrap_err();
        assert_eq!(failure.error, AnalysisError::Cancelled(AnalysisCancelled));
        assert!(Arc::ptr_eq(&syntax, &failure.named.syntax));
        assert_eq!(failure.named.syntax_diagnostics(), reports);
        assert_eq!(failure.named.recovery, records);
        assert_eq!(
            format!(
                "{:?};{:?};{:?}",
                failure.named.index(),
                store.symbols,
                store.scopes
            ),
            before
        );
        let crate::ClassPreparation::Prepared { file, diagnostics } =
            crate::ClassPreparation::from_named_controlled(
                *failure.named,
                &store,
                &CancellationToken::new(),
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(file.recovered_bodies(), records);
        assert_eq!(
            diagnostics
                .iter()
                .filter_map(|d| match d {
                    crate::PreparationDiagnostic::Syntax(d) => Some(d.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            reports
        );
        for body in file.recovered_bodies() {
            assert!(file.index().body_is_unavailable(body.declaration.symbol));
        }
    }
}

#[test]
fn projection_keeps_only_recovery_records_of_included_classes() {
    let text = "class Omitted { 42; def one(): Int = take( }; class Kept { def one(): Int = take(\n def good(): Int = 7\n}";
    let mut store = SemanticStore::new();
    let named = bound(text, &mut store)
        .name_recovering_calls_controlled(
            "C.scala",
            &mut store,
            &mut Packages::new(),
            &CancellationToken::new(),
        )
        .unwrap();
    assert_eq!(named.recovery.len(), 2);
    let expected = named.recovery[1].clone();
    let projection = named
        .project_classes_controlled(&store, &CancellationToken::new())
        .unwrap();
    assert_eq!(projection.file.classes().len(), 1);
    assert_eq!(projection.file.recovered_bodies(), [expected]);
    let [report] = projection.rejections.as_slice() else {
        panic!()
    };
    let range = report.location.unwrap().span().range();
    assert_eq!(&text[range.start() as usize..range.end() as usize], "42");
}
