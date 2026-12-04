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

fn inspection_attempt(allowed: usize, parent: bool) -> usize {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(
        "class Base(n: Int); class C(n: Int) extends Base(n + 1) { def good(): Int = 7; def run(x: Int): Int = { val saved = x + 1; if saved > 0 then saved else 0 } }",
    );
    let (good, _) = method_definition_and_rhs(&parsed, &store, &index, source, "good");
    let (owner, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let SourceDefinition::Canonical {
        tree: good_tree, ..
    } = index.definition_of(good).unwrap()
    else {
        panic!()
    };
    let TreeKind::Block(block) = &parsed.ast.get(rhs).kind else {
        panic!()
    };
    let target = block.expr;
    let (class, parent_tree, argument) = parsed
        .ast
        .iter()
        .find_map(|(tree, node)| {
            let TreeKind::TypeDef(def) = &node.kind else {
                return None;
            };
            if store.names.resolve(def.name.as_name().text()) != "C" {
                return None;
            }
            let TreeKind::Template(template) = &parsed.ast.get(def.rhs).kind else {
                return None;
            };
            let parent = template.parents[0];
            let TreeKind::Apply(call) = &parsed.ast.get(parent).kind else {
                return None;
            };
            Some((index.symbol_at(source, tree).unwrap(), parent, call.args[0]))
        })
        .unwrap();
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let good_root = typer.type_method_definition(good_tree).unwrap();
    typer.complete_symbol(owner).unwrap();
    typer.complete_symbol(class).unwrap();
    let arena = typer.typed_ast().checkpoint();
    let control = Arc::new(Checkpoints::new(allowed));
    let mut typer = typer.controlled(control.clone());
    let result = if parent {
        typer.inspect_parent_arguments(class, parent_tree, |probe, context| {
            // Deliberately swallow the internal carrier: the outer boundary
            // must still report operational cancellation.
            probe.type_expression(argument, context).is_ok()
        })
    } else {
        typer.inspect_method_expression(owner, target, |probe, context| {
            probe.type_expression(target, context).is_ok()
        })
    };
    if allowed == usize::MAX {
        assert_eq!(result.unwrap(), Some(true));
    } else {
        assert!(
            matches!(result, Err(AnalysisError::Cancelled(AnalysisCancelled))),
            "{result:?} at {allowed}, parent={parent}"
        );
        let mut retry = typer
            .into_uncontrolled()
            .controlled(Arc::new(CancellationToken::new()));
        let result = if parent {
            retry.inspect_parent_arguments(class, parent_tree, |probe, context| {
                probe.type_expression(argument, context).is_ok()
            })
        } else {
            retry.inspect_method_expression(owner, target, |probe, context| {
                probe.type_expression(target, context).is_ok()
            })
        };
        assert_eq!(result.unwrap(), Some(true));
        typer = retry;
    }
    assert_eq!(typer.state().typed_ast().checkpoint(), arena);
    assert_eq!(
        typer.state().source_typed_index().get(source, good_tree),
        Some(good_root)
    );
    control.calls.load(Ordering::Relaxed)
}

#[test]
fn inspection_probes_inherit_control_and_do_not_hide_swallowed_cancellation() {
    for parent in [false, true] {
        let count = inspection_attempt(usize::MAX, parent);
        assert!(count > 5);
        for allowed in 0..count {
            inspection_attempt(allowed, parent);
        }
    }
}

#[test]
fn a_callback_request_is_observed_before_its_value_can_escape() {
    let (parsed, mut store, packages, defs, index, source) =
        parse_and_name("class C { def run(): Int = 7 }");
    let (owner, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let token = Arc::new(CancellationToken::new());
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages)
        .controlled(token.clone());
    assert!(matches!(
        typer.inspect_method_expression(owner, rhs, |_, _| {
            token.cancel();
            42
        }),
        Err(AnalysisError::Cancelled(AnalysisCancelled))
    ));
}

#[test]
fn a_rejected_inspection_prefix_keeps_its_typed_error_and_rolls_back() {
    let (parsed, mut store, packages, defs, index, source) =
        parse_and_name("class C { def run(): Int = { val saved: Int = false; saved } }");
    let (owner, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let TreeKind::Block(block) = &parsed.ast.get(rhs).kind else {
        panic!()
    };
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    typer.complete_symbol(owner).unwrap();
    let before = typer.store().checkpoint();
    let mut typer = typer.controlled(Arc::new(CancellationToken::new()));
    let result = typer.inspect_method_expression(owner, block.expr, |_, _| {
        panic!("a bad prefix must withhold its callback")
    });
    assert!(matches!(
        result,
        Err(AnalysisError::Failed(
            TyperError::LocalValueTypeMismatch { .. }
        ))
    ));
    assert_eq!(typer.state().store().checkpoint(), before);
}
