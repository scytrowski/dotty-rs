use crate::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use crate::*;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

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
fn fresh() -> Arc<dyn AnalysisControl> {
    Arc::new(CancellationToken::new())
}
fn prepare(texts: &[&str]) -> (SemanticStore, Definitions, Packages, Vec<NamedClassSource>) {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let files = texts
        .iter()
        .enumerate()
        .map(|(i, text)| {
            parse_source(SourceId::from_index(i as u32), text, Default::default())
                .unwrap()
                .bind(&mut store.names)
                .name(&format!("S{i}.scala"), &mut store, &mut packages)
                .unwrap()
                .into_classes(&store)
                .unwrap()
        })
        .collect();
    (store, defs, packages, files)
}
fn header_attempt(allowed: usize) -> usize {
    let (mut store, defs, packages, files) = prepare(&[
        "class Base(start: Int); class Mid(start: Int) extends Base(start); class Leaf(start: Int) extends Mid(start)",
    ]);
    let sources = NamedClassSources::new(&files, &store).unwrap();
    let mid = files[0].classes()[1].symbol;
    let leaf = files[0].classes()[2].symbol;
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut initial = ClassHeaderPhase::prepare(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    assert!(matches!(
        initial.attempt(mid).unwrap().completion,
        typer::SignatureCompletion::Complete(_)
    ));
    drop(initial);
    let before = store.checkpoint();
    let before_arena = arena.checkpoint();
    let before_bindings: Vec<_> = files[0]
        .ast()
        .iter()
        .map(|(tree, _)| (tree, bindings.get(files[0].source(), tree)))
        .collect();
    let control = Arc::new(Budget::new(allowed));
    let mut phase = ClassHeaderPhase::begin(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    let result = phase.attempt_controlled(leaf, control.clone());
    if allowed == usize::MAX {
        assert!(matches!(
            result.unwrap().completion,
            typer::SignatureCompletion::Complete(_)
        ));
        return control.calls.load(Ordering::Relaxed);
    }
    assert!(matches!(
        result,
        Err(AnalysisError::Cancelled(AnalysisCancelled))
    ));
    assert!(phase.dependencies().blockage(leaf).is_none());
    let report = phase.finish();
    assert!(report.failures.is_empty());
    assert!(report.remaining.contains(&leaf));
    assert_eq!(store.checkpoint(), before);
    assert_eq!(arena.checkpoint(), before_arena);
    for (tree, expected) in before_bindings {
        assert_eq!(bindings.get(files[0].source(), tree), expected);
    }
    let mut retry = ClassHeaderPhase::begin(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    retry.complete_all_controlled(fresh()).unwrap();
    let report = retry.finish();
    assert_eq!(report.ready.len(), 3);
    assert!(report.failures.is_empty());
    control.calls.load(Ordering::Relaxed)
}
#[test]
fn header_cancellation_restores_published_parent_bindings_at_every_checkpoint() {
    let count = header_attempt(usize::MAX);
    assert!(count > 5);
    for allowed in 0..count {
        header_attempt(allowed);
    }
}
#[test]
fn cancelled_provider_does_not_poison_a_cross_file_waiter() {
    let (mut store, defs, packages, files) = prepare(&[
        "class A(b: B) { def answer = b.value() }",
        "class B { def value(): Int = 7 }",
    ]);
    let sources = NamedClassSources::new(&files, &store).unwrap();
    let answer = files[0].classes()[0].methods().next().unwrap().symbol;
    let value = files[1].classes()[0].methods().next().unwrap().symbol;
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut headers = ClassHeaderPhase::begin(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    headers
        .prepare_constructors_controlled(NoResolver, fresh())
        .unwrap();
    headers.complete_all_controlled(fresh()).unwrap();
    let ready = headers.finish().ready;
    let selection = sources.member_signatures(ready, &store).unwrap();
    let mut phase = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    assert_eq!(
        phase
            .attempt_controlled(answer, NoResolver, fresh())
            .unwrap()
            .completion,
        typer::SignatureCompletion::BlockedOn(value)
    );
    assert!(matches!(
        phase.attempt_controlled(value, NoResolver, Arc::new(Budget::new(3))),
        Err(AnalysisError::Cancelled(_))
    ));
    assert_eq!(
        phase.dependencies().blockage(answer),
        Some(SignatureBlockage::Pending(value))
    );
    assert!(!phase.is_ready(value));
    let completion = phase
        .attempt_controlled(value, NoResolver, fresh())
        .unwrap();
    assert_eq!(completion.retry, [answer]);
    phase.complete_all_controlled(NoResolver, fresh()).unwrap();
    let report = phase.finish();
    assert_eq!(report.ready.len(), 2);
    assert!(report.failures.is_empty());
    assert!(report.blockages.is_empty());
}
fn body_attempt(allowed: usize) -> usize {
    let (mut store, defs, packages, files) = prepare(&[
        "class C { def good(): Int = 7; def run(value: Int): Int = { val n = value + 1; if n > 0 then n else 0 } }",
    ]);
    let sources = NamedClassSources::new(&files, &store).unwrap();
    let class = files[0].classes()[0].symbol;
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut headers = ClassHeaderPhase::prepare(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    headers.complete_all();
    let ready = headers.finish().ready;
    let selection = sources.member_signatures(ready, &store).unwrap();
    let mut phase = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    phase.complete_all(NoResolver);
    let (_, work) = phase.finish_with_body_work();
    let control = Arc::new(Budget::new(allowed));
    let result = work.check_controlled(
        class,
        &mut store,
        defs,
        &packages,
        &mut arena,
        NoResolver,
        control.clone(),
    );
    if allowed == usize::MAX {
        assert!(result.unwrap().body.is_ok());
        return control.calls.load(Ordering::Relaxed);
    }
    let cancelled = result.unwrap_err();
    assert!(cancelled.partial.body.as_ref().unwrap_err().is_empty());
    let (partial, report) = cancelled.partial.into_parts();
    assert!(report.errors.is_empty());
    let mut retained = CheckedClassBodies::default();
    retained.record(partial).unwrap();
    assert!(matches!(
        retained.complete(class),
        Err(CheckedBodyError::Partial(_) | CheckedBodyError::Invalid(_))
    ));
    let check = work
        .check_controlled(
            class,
            &mut store,
            defs,
            &packages,
            &mut arena,
            NoResolver,
            fresh(),
        )
        .unwrap();
    assert!(check.body.is_ok());
    control.calls.load(Ordering::Relaxed)
}
#[test]
fn interrupted_body_pass_preserves_partial_evidence_and_never_looks_complete() {
    let count = body_attempt(usize::MAX);
    for allowed in 0..count {
        body_attempt(allowed);
    }
}

#[test]
fn constructor_preparation_can_resume_without_turning_cancellation_into_a_failure() {
    let mut observed_partial = false;
    for allowed in 0..50 {
        let (mut store, defs, packages, files) =
            prepare(&["class A(value: Int); class B(value: Boolean)"]);
        let sources = NamedClassSources::new(&files, &store).unwrap();
        let a = files[0].classes()[0].constructor;
        let b = files[0].classes()[1].constructor;
        let mut arena = AstArena::new();
        let mut bindings = ClassHeaderBindings::default();
        let mut phase = ClassHeaderPhase::begin(
            &sources,
            &mut store,
            defs,
            &packages,
            &mut arena,
            &mut bindings,
        );
        if phase
            .prepare_constructors_controlled(NoResolver, Arc::new(Budget::new(allowed)))
            .is_ok()
        {
            break;
        }
        let report = phase.finish();
        assert!(report.failures.is_empty());
        observed_partial |= matches!(store.symbols.info(a), core::SymbolInfo::Complete(_))
            && matches!(store.symbols.info(b), core::SymbolInfo::Missing);
        let mut retry = ClassHeaderPhase::begin(
            &sources,
            &mut store,
            defs,
            &packages,
            &mut arena,
            &mut bindings,
        );
        retry
            .prepare_constructors_controlled(NoResolver, fresh())
            .unwrap();
        retry.complete_all_controlled(fresh()).unwrap();
        let report = retry.finish();
        assert!(report.failures.is_empty());
        assert_eq!(report.ready.len(), 2);
    }
    assert!(
        observed_partial,
        "cancellation after one committed constructor was exercised"
    );
}

mod source_indexes;
