use super::*;
use dotty_core::{AnalysisCancelled, AnalysisControl, AnalysisError, CancellationToken};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct Checkpoints {
    calls: AtomicUsize,
    allowed: usize,
}

impl Checkpoints {
    fn new(allowed: usize) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            allowed,
        }
    }
}

impl AnalysisControl for Checkpoints {
    fn check(&self) -> Result<(), AnalysisCancelled> {
        if self.calls.fetch_add(1, Ordering::Relaxed) < self.allowed {
            Ok(())
        } else {
            Err(AnalysisCancelled)
        }
    }
}

fn attempt(allowed: usize, body: bool) -> usize {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class C { def good(): Int = 7; def bad(value: Int): Int = { val n = value + 1; if n > 0 then n else 0 } }",
    );
    let (good, _) = method_definition_and_rhs(&parsed, &store, &index, source, "good");
    let (bad, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "bad");
    let Some(SourceDefinition::Canonical {
        tree: good_tree, ..
    }) = index.definition_of(good)
    else {
        panic!()
    };
    let Some(SourceDefinition::Canonical { tree: bad_tree, .. }) = index.definition_of(bad) else {
        panic!()
    };
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let committed = typer.type_method_definition(good_tree).unwrap();
    if body {
        typer.complete_symbol(bad).unwrap();
    }
    let checkpoint = typer.store().checkpoint();
    let arena = typer.typed_ast().checkpoint();
    let info = *typer.store().symbols.info(bad);
    let control = Arc::new(Checkpoints::new(allowed));
    let mut controlled = typer.controlled(control.clone());
    let outcome = if body {
        controlled.type_method_definition(bad_tree).map(|_| ())
    } else {
        controlled.complete_symbol(bad).map(|_| ())
    };
    if allowed == usize::MAX {
        outcome.unwrap();
        return control.calls.load(Ordering::Relaxed);
    }
    assert!(
        matches!(outcome, Err(AnalysisError::Cancelled(AnalysisCancelled))),
        "{outcome:?}, allowed={allowed}"
    );
    assert_eq!(controlled.state().store().checkpoint(), checkpoint);
    assert_eq!(controlled.state().typed_ast().checkpoint(), arena);
    assert_eq!(*controlled.state().store().symbols.info(bad), info);
    assert_eq!(
        controlled
            .state()
            .source_typed_index()
            .get(source, good_tree),
        Some(committed)
    );
    assert!(
        controlled
            .state()
            .source_typed_index()
            .get(source, bad_tree)
            .is_none()
    );
    assert!(
        controlled
            .state()
            .source_typed_index()
            .get(source, rhs)
            .is_none()
    );
    assert!(controlled.state().diagnostics().is_empty());
    let again = controlled.complete_symbol(bad);
    assert!(matches!(
        again,
        Err(AnalysisError::Cancelled(AnalysisCancelled))
    ));
    let mut retry = controlled
        .into_uncontrolled()
        .controlled(Arc::new(CancellationToken::new()));
    retry.complete_symbol(bad).unwrap();
    retry.type_method_definition(bad_tree).unwrap();
    assert_eq!(
        retry.state().source_typed_index().get(source, good_tree),
        Some(committed)
    );
    assert!(
        retry
            .state()
            .source_typed_index()
            .get(source, bad_tree)
            .is_some()
    );
    control.calls.load(Ordering::Relaxed)
}

#[test]
fn every_signature_checkpoint_rolls_back_only_the_interrupted_attempt() {
    let checkpoints = attempt(usize::MAX, false);
    assert!(checkpoints > 3, "must enter signature work");
    for allowed in 0..checkpoints {
        attempt(allowed, false);
    }
}

#[test]
fn every_body_checkpoint_preserves_the_committed_sibling_and_allows_retry() {
    let checkpoints = attempt(usize::MAX, true);
    assert!(checkpoints > 10, "must enter local/conditional body work");
    for allowed in 0..checkpoints {
        attempt(allowed, true);
    }
}

#[test]
fn controlled_errors_keep_the_original_adt_and_precancelled_operations_do_not_start() {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name("class C");
    let checkpoint = store.checkpoint();
    let unknown = store
        .symbols
        .alloc(store.symbols.get(defs.object_class).clone());
    store.rollback_to(checkpoint);
    let token = Arc::new(CancellationToken::new());
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages)
        .controlled(token.clone());
    assert!(
        matches!(typer.complete_symbol(unknown), Err(AnalysisError::Failed(TyperError::UnknownSymbol { symbol })) if symbol == unknown)
    );
    token.cancel();
    assert!(matches!(
        typer.complete_symbol(unknown),
        Err(AnalysisError::Cancelled(AnalysisCancelled))
    ));
    assert_eq!(typer.state().store().checkpoint(), checkpoint);
    assert_eq!(TyperError::AnalysisCancelled.diagnostic_code(), None);
}
