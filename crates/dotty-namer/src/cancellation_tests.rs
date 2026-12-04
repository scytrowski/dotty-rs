use crate::*;
use dotty_core::{
    AnalysisCancelled, AnalysisControl, AnalysisError, CancellationToken, Definitions, Packages,
    SemanticStore, SourceId, SourceText,
};
use dotty_lexer::ContextualScanner;
use dotty_parser::{ParseResult, Parser};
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
fn parse(text: &str, id: SourceId, store: &mut SemanticStore) -> ParseResult {
    let result = Parser::new(
        SourceText::new(text).unwrap(),
        id,
        ContextualScanner::new(text).unwrap(),
        &mut store.names,
    )
    .source_compilation_unit();
    assert!(result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    result
}
fn name(
    parsed: &ParseResult,
    id: SourceId,
    store: &mut SemanticStore,
    packages: &mut Packages,
    control: &dyn AnalysisControl,
) -> Result<NamingOutcome, AnalysisError<NamerError>> {
    name_compilation_unit_with_diagnostics_controlled(
        &parsed.ast,
        parsed.root,
        id,
        "Unit.scala",
        SourceParseStatus::Clean,
        store,
        packages,
        control,
    )
}
fn snapshot(store: &SemanticStore) -> String {
    format!("{:?};{:?}", store.symbols, store.scopes)
}
fn attempt(text: &str, allowed: usize) -> usize {
    let mut store = SemanticStore::new();
    Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let earlier_id = SourceId::from_index(0);
    let earlier = parse(
        "package p; class Earlier[T](val seed: T) { def value(x: Int = 7): Int = x }",
        earlier_id,
        &mut store,
    );
    let NamingOutcome::Named {
        index: earlier_index,
        ..
    } = name(
        &earlier,
        earlier_id,
        &mut store,
        &mut packages,
        &CancellationToken::new(),
    )
    .unwrap()
    else {
        panic!()
    };
    let id = SourceId::from_index(1);
    let parsed = parse(text, id, &mut store);
    let before = store.checkpoint();
    let old = snapshot(&store);
    let mark = packages.mark();
    let probe = Budget::new(allowed);
    let result = name(&parsed, id, &mut store, &mut packages, &probe);
    if allowed == usize::MAX {
        assert!(
            matches!(result, Ok(NamingOutcome::Named { .. })),
            "{result:?}"
        );
    } else {
        assert!(
            matches!(result, Err(AnalysisError::Cancelled(AnalysisCancelled))),
            "budget={allowed}: {result:?}"
        );
        assert_eq!(store.checkpoint(), before, "budget={allowed}");
        assert_eq!(snapshot(&store), old, "budget={allowed}");
        assert_eq!(packages.mark(), mark);
        assert!(packages.get(&["p", "fresh"]).is_none());
        assert!(matches!(
            name(&parsed, id, &mut store, &mut packages, &probe),
            Err(AnalysisError::Cancelled(_))
        ));
        let retry = name(
            &parsed,
            id,
            &mut store,
            &mut packages,
            &CancellationToken::new(),
        )
        .unwrap();
        assert!(matches!(retry, NamingOutcome::Named { .. }));
        for (tree, _) in earlier.ast.iter() {
            if let Some(symbol) = earlier_index.symbol_at(earlier_id, tree) {
                assert!(store.symbols.contains(symbol));
            }
        }
    }
    probe.calls.load(Ordering::Relaxed)
}

#[test]
fn every_naming_checkpoint_rolls_back_and_can_retry_beside_an_earlier_unit() {
    for text in [
        "package p; class A[T](val x: T) { var count: Int = 0; def f(y: Int = 7): Int = y }; object A {}",
        "package p.fresh; case class Box[T](value: T); case class Pair(x: Int, y: Int); enum Color { case Red, Blue }; def top(x: Int): Int = x",
        "package p; class Outer { class Inner(val n: Int); object Inner {}; def f[A](a: A)(n: Int): A = a }; class Last",
    ] {
        let count = attempt(text, usize::MAX);
        assert!(count > 5);
        for allowed in 0..count {
            attempt(text, allowed);
        }
    }
}

#[test]
fn controlled_naming_retains_source_rejections_and_structural_failures() {
    let mut store = SemanticStore::new();
    Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let id = SourceId::from_index(4);
    let parsed = parse(
        "class C { private[Missing] val n: Int = 7 }",
        id,
        &mut store,
    );
    let before = store.checkpoint();
    let ordinary = name_compilation_unit_with_diagnostics(
        &parsed.ast,
        parsed.root,
        id,
        "C.scala",
        SourceParseStatus::Clean,
        &mut store,
        &mut packages,
    )
    .unwrap();
    let probe = Budget::new(usize::MAX);
    let controlled = name(&parsed, id, &mut store, &mut packages, &probe).unwrap();
    assert!(matches!(controlled, NamingOutcome::Rejected { .. }));
    assert_eq!(format!("{controlled:?}"), format!("{ordinary:?}"));
    assert_eq!(store.checkpoint(), before);
    // At this last checkpoint a confirmed source diagnostic already exists.
    // The operational interruption must still win, with no rejection escaped.
    let cancelled = name(
        &parsed,
        id,
        &mut store,
        &mut packages,
        &Budget::new(probe.calls.load(Ordering::Relaxed) - 1),
    );
    assert!(matches!(
        cancelled,
        Err(AnalysisError::Cancelled(AnalysisCancelled))
    ));
    assert_eq!(store.checkpoint(), before);
    let non_root = parsed
        .ast
        .iter()
        .find(|(_, t)| !matches!(t.kind, dotty_core::TreeKind::PackageDef(_)))
        .unwrap()
        .0;
    assert!(
        matches!(name_compilation_unit_with_diagnostics_controlled(&parsed.ast, non_root, id, "C.scala", SourceParseStatus::Clean, &mut store, &mut packages, &CancellationToken::new()), Err(AnalysisError::Failed(NamerError::RootIsNotPackage { tree_index })) if tree_index == non_root.index())
    );
    assert_eq!(store.checkpoint(), before);
}
