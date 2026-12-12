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
fn bound(text: &str, store: &mut SemanticStore) -> ParsedSource<SyntaxDiagnostic> {
    crate::parse_source(SourceId::from_index(7), text, Default::default())
        .unwrap()
        .bind(&mut store.names)
}
fn attempt(text: &str, recovered: bool, allowed: usize) -> usize {
    let mut store = SemanticStore::new();
    let mut packages = Packages::new();
    crate::parse_source(
        SourceId::from_index(0),
        "package p; class Earlier",
        Default::default(),
    )
    .unwrap()
    .bind(&mut store.names)
    .name("Earlier.scala", &mut store, &mut packages)
    .unwrap();
    let parsed = bound(text, &mut store);
    let before = store.checkpoint();
    let old = format!("{:?};{:?}", store.symbols, store.scopes);
    let mark = packages.mark();
    let probe = Budget::new(allowed);
    let result = if recovered {
        parsed.prepare_classes_recovering_calls_controlled(
            "A.scala",
            &mut store,
            &mut packages,
            &probe,
        )
    } else {
        parsed.prepare_classes_controlled("A.scala", &mut store, &mut packages, &probe)
    };
    if allowed == usize::MAX {
        let ClassPreparation::Prepared { file, diagnostics } = result.unwrap() else {
            panic!()
        };
        assert_eq!(file.classes().len(), 1);
        assert_eq!(file.recovered_bodies().len(), usize::from(recovered));
        assert_eq!(!diagnostics.is_empty(), recovered);
    } else {
        assert!(matches!(result, Err(AnalysisCancelled)), "budget={allowed}");
        assert_eq!(store.checkpoint(), before);
        assert_eq!(format!("{:?};{:?}", store.symbols, store.scopes), old);
        assert_eq!(packages.mark(), mark);
        let retry = bound(text, &mut store);
        let retry = if recovered {
            retry.prepare_classes_recovering_calls_controlled(
                "A.scala",
                &mut store,
                &mut packages,
                &CancellationToken::new(),
            )
        } else {
            retry.prepare_classes_controlled(
                "A.scala",
                &mut store,
                &mut packages,
                &CancellationToken::new(),
            )
        }
        .unwrap();
        assert!(matches!(retry, ClassPreparation::Prepared { .. }));
    }
    probe.calls.load(Ordering::Relaxed)
}

#[test]
fn strict_and_recovered_preparation_roll_back_at_every_naming_checkpoint() {
    for (text, recovered) in [
        (
            "package p; class A(val count: Int) { def f(n: Int = 7): Int = n }",
            false,
        ),
        (
            "package p; class A { def good(): Int = 7; def editing(): Int = add( }",
            true,
        ),
    ] {
        let count = attempt(text, recovered, usize::MAX);
        for allowed in 0..count {
            attempt(text, recovered, allowed);
        }
    }
}

#[test]
fn controlled_naming_errors_keep_the_original_payload_and_position() {
    for (text, code, site) in [
        (
            "class C { val hidden: Int 1 }",
            "parser.declaration.expected_value_equals",
            "1",
        ),
        (
            "class C { private[Missing] val n: Int = 7 }",
            "namer.visibility.invalid_qualifier",
            "Missing",
        ),
    ] {
        let mut store = SemanticStore::new();
        let parsed = bound(text, &mut store);
        let before = store.checkpoint();
        let ClassPreparation::Rejected { diagnostics, .. } = parsed
            .prepare_classes_controlled(
                "C.scala",
                &mut store,
                &mut Packages::new(),
                &CancellationToken::new(),
            )
            .unwrap()
        else {
            panic!()
        };
        let [diagnostic] = &diagnostics[..] else {
            panic!()
        };
        assert_eq!(diagnostic.code(), Some(code));
        let range = diagnostic.location().unwrap().span().range();
        assert_eq!(&text[range.start() as usize..range.end() as usize], site);
        assert_eq!(store.checkpoint(), before);
        assert!(matches!(
            diagnostic,
            PreparationDiagnostic::Syntax(_) | PreparationDiagnostic::Naming(_)
        ));
    }
    let mut store = SemanticStore::new();
    let mut parsed = bound("class C", &mut store);
    let tree = parsed
        .syntax
        .ast
        .iter()
        .find(|(_, t)| matches!(t.kind, crate::core::TreeKind::TypeDef(_)))
        .unwrap()
        .0;
    parsed.syntax.root = tree;
    assert!(
        matches!(parsed.name_controlled("C.scala", &mut store, &mut Packages::new(), &CancellationToken::new()), Err(AnalysisError::Failed(NameSourceError::Namer { error: NamerError::RootIsNotPackage { tree_index }, .. })) if tree_index == tree.index())
    );
}

#[test]
fn projection_runs_after_naming_commit_without_a_late_cancellation_rollback() {
    // Measure exactly through the naming commit. The preparation wrapper may
    // only perform checks before it; projection must not add another check.
    let text = "trait T";
    let mut store = SemanticStore::new();
    let probe = Budget::new(usize::MAX);
    bound(text, &mut store)
        .name_controlled("T.scala", &mut store, &mut Packages::new(), &probe)
        .unwrap();
    let count = probe.calls.load(Ordering::Relaxed);
    let mut store = SemanticStore::new();
    let parsed = bound(text, &mut store);
    let before = store.checkpoint();
    let budget = Budget::new(count);
    let ClassPreparation::Prepared { file, diagnostics } = parsed
        .prepare_classes_controlled("T.scala", &mut store, &mut Packages::new(), &budget)
        .unwrap()
    else {
        panic!()
    };
    assert!(file.classes().is_empty());
    assert!(matches!(
        &diagnostics[..],
        [PreparationDiagnostic::Declaration(_)]
    ));
    assert_ne!(store.checkpoint(), before);
    assert_eq!(budget.check(), Err(AnalysisCancelled));
}

#[test]
fn already_named_preparation_retries_after_commit_and_keeps_ordered_typed_findings() {
    let text = "class A; trait Unsupported; class B { def value(): Int = 7 }";
    let mut store = SemanticStore::new();
    let named = bound(text, &mut store)
        .name("A.scala", &mut store, &mut Packages::new())
        .unwrap();
    let probe = Budget::new(usize::MAX);
    let result = ClassPreparation::from_named_controlled(named, &store, &probe).unwrap();
    assert!(matches!(result, ClassPreparation::Prepared { .. }));
    for allowed in 0..probe.calls.load(Ordering::Relaxed) {
        let mut store = SemanticStore::new();
        let named = bound(text, &mut store)
            .name("A.scala", &mut store, &mut Packages::new())
            .unwrap();
        let before = format!("{:?};{:?}", store.symbols, store.scopes);
        let failure = ClassPreparation::from_named_controlled(named, &store, &Budget::new(allowed))
            .unwrap_err();
        assert_eq!(failure.error, AnalysisCancelled);
        assert_eq!(format!("{:?};{:?}", store.symbols, store.scopes), before);
        let ClassPreparation::Prepared { file, diagnostics } =
            ClassPreparation::from_named_controlled(
                *failure.named,
                &store,
                &CancellationToken::new(),
            )
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(file.classes().len(), 2);
        let [PreparationDiagnostic::Declaration(report)] = diagnostics.as_slice() else {
            panic!("expected one typed projection finding")
        };
        assert!(matches!(report.error, DeclarationError::Unsupported { .. }));
        let range = report.location.unwrap().span().range();
        assert_eq!(
            &text[range.start() as usize..range.end() as usize],
            "trait Unsupported"
        );
        assert_eq!(format!("{:?};{:?}", store.symbols, store.scopes), before);
    }
}
