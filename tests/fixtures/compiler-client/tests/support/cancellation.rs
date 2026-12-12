//! Cancellation is consumed exclusively through the public dotty dependency.
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use dotty::jvm::{GeneratedClass, JvmCompilationUnit};
use dotty::jvm_class_plan::JvmClassPlanner;
use dotty::*;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

struct Checkpoints {
    allowed: usize,
    calls: AtomicUsize,
}
impl Checkpoints {
    fn new(allowed: usize) -> Self {
        Self {
            allowed,
            calls: AtomicUsize::new(0),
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
fn fresh() -> Arc<dyn AnalysisControl> {
    Arc::new(CancellationToken::new())
}

fn compile(
    reverse: bool,
    cancel_body: Option<usize>,
    cancel_signature: bool,
) -> (Vec<GeneratedClass>, usize) {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut inputs = [
        (
            "A.scala",
            "package demo\nclass A { def good(): Int = 7; def value(): Int = { val n = 40; n } }",
        ),
        ("B.scala", "package demo\nclass B { def value(): Int = 7 }"),
    ];
    if reverse {
        inputs.reverse();
    }
    let files: Vec<_> = inputs
        .iter()
        .enumerate()
        .map(|(i, (filename, text))| {
            let source = SourceId::from_index(i as u32);
            if cancel_signature && *filename == "A.scala" {
                let editing = parse_source(
                    source,
                    "class A {\n def editing(): Int = only(7,\n def good(): Int = 40\n}",
                    Default::default(),
                )
                .unwrap()
                .bind(&mut store.names);
                let probe = Checkpoints::new(usize::MAX);
                assert!(editing.supports_call_recovery_controlled(&probe).unwrap());
                let count = probe.calls.load(Ordering::Relaxed);
                for allowed in [0, count / 2, count - 1] {
                    assert_eq!(
                        editing.supports_call_recovery_controlled(&Checkpoints::new(allowed)),
                        Err(AnalysisCancelled)
                    );
                }
                let before = store.checkpoint();
                let old = format!("{:?};{:?}", store.symbols, store.scopes);
                let mark = packages.mark();
                assert!(matches!(
                    editing.prepare_classes_recovering_calls_controlled(
                        filename,
                        &mut store,
                        &mut packages,
                        &Checkpoints::new(count / 2),
                    ),
                    Err(AnalysisCancelled)
                ));
                assert_eq!(store.checkpoint(), before);
                assert_eq!(format!("{:?};{:?}", store.symbols, store.scopes), old);
                assert_eq!(packages.mark(), mark);
            }
            if cancel_signature && *filename == "A.scala" {
                let names: Vec<_> = store.names.spellings().map(str::to_owned).collect();
                assert!(matches!(
                    parse_source_controlled(
                        source,
                        text,
                        Default::default(),
                        Arc::new(Checkpoints::new(5))
                    ),
                    Err(AnalysisError::Cancelled(AnalysisCancelled))
                ));
                assert_eq!(store.names.spellings().collect::<Vec<_>>(), names);
            }
            let parsed = parse_source_controlled(source, text, Default::default(), fresh())
                .unwrap()
                .bind_controlled(&mut store.names, fresh().as_ref())
                .unwrap();
            let parsed = if cancel_signature && *filename == "A.scala" {
                let mut scratch = SemanticStore::new();
                Definitions::bootstrap(&mut scratch);
                let probe = Checkpoints::new(usize::MAX);
                parse_source(source, text, Default::default())
                    .unwrap()
                    .bind(&mut scratch.names)
                    .name_controlled(filename, &mut scratch, &mut Packages::new(), &probe)
                    .unwrap();
                let count = probe.calls.load(Ordering::Relaxed);
                let before = store.checkpoint();
                let old = format!("{:?};{:?}", store.symbols, store.scopes);
                let mark = packages.mark();
                assert!(matches!(
                    parsed.name_controlled(
                        filename,
                        &mut store,
                        &mut packages,
                        &Checkpoints::new(count - 1)
                    ),
                    Err(AnalysisError::Cancelled(AnalysisCancelled))
                ));
                assert_eq!(store.checkpoint(), before);
                assert_eq!(format!("{:?};{:?}", store.symbols, store.scopes), old);
                assert_eq!(packages.mark(), mark);
                parse_source_controlled(source, text, Default::default(), fresh())
                    .unwrap()
                    .bind_controlled(&mut store.names, fresh().as_ref())
                    .unwrap()
            } else {
                parsed
            };
            let named = parsed
                .name_controlled(filename, &mut store, &mut packages, fresh().as_ref())
                .unwrap();
            let named = if cancel_signature {
                let before = store.checkpoint();
                let source_ast = named.syntax().root;
                let probe = Checkpoints::new(usize::MAX);
                let _classes = source_declarations::source_classes_controlled(
                    &named.syntax().ast,
                    named.syntax().root,
                    named.source(),
                    named.index(),
                    &store,
                    &probe,
                )
                .unwrap();
                let count = probe.calls.load(Ordering::Relaxed);
                let failure = named
                    .into_classes_controlled(&store, &Checkpoints::new(count / 2))
                    .unwrap_err();
                assert!(matches!(
                    failure.error,
                    AnalysisError::Cancelled(AnalysisCancelled)
                ));
                assert_eq!(failure.named.syntax().root, source_ast);
                assert_eq!(store.checkpoint(), before);
                *failure.named
            } else {
                named
            };
            named
                .into_classes_controlled(&store, fresh().as_ref())
                .unwrap()
        })
        .collect();
    let probe = Checkpoints::new(usize::MAX);
    let previous = NamedClassSources::new_controlled(&files, &store, &probe).unwrap();
    if cancel_signature {
        let checkpoint = store.checkpoint();
        let old = format!("{:?};{:?}", store.symbols, store.scopes);
        let count = probe.calls.load(Ordering::Relaxed);
        for allowed in [0, count / 2, count - 1] {
            assert!(matches!(
                NamedClassSources::new_controlled(&files, &store, &Checkpoints::new(allowed)),
                Err(AnalysisError::Cancelled(AnalysisCancelled))
            ));
            assert_eq!(store.checkpoint(), checkpoint);
            assert_eq!(format!("{:?};{:?}", store.symbols, store.scopes), old);
            for (file, class) in previous.classes() {
                assert_eq!(
                    previous.declaration(class.symbol).unwrap().0.source(),
                    file.source()
                );
            }
        }
    }
    let sources = NamedClassSources::new_controlled(&files, &store, fresh().as_ref()).unwrap();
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
    let headers = headers.finish();
    assert!(headers.failures.is_empty());
    let selection = sources.member_signatures(headers.ready, &store).unwrap();
    let mut signatures = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    if cancel_signature {
        let member = selection.members()[0];
        assert!(matches!(
            signatures.attempt_controlled(member, NoResolver, Arc::new(Checkpoints::new(3))),
            Err(AnalysisError::Cancelled(AnalysisCancelled))
        ));
        assert!(!signatures.is_ready(member));
        assert!(signatures.dependencies().blockage(member).is_none());
    }
    signatures
        .complete_all_controlled(NoResolver, fresh())
        .unwrap();
    let (report, work) = signatures.finish_with_body_work();
    assert!(report.failures.is_empty());
    let mut bodies = CheckedClassBodies::default();
    let mut measured = 0;
    for (file, class) in sources.classes() {
        let is_a = inputs[file.source().index() as usize].0 == "A.scala";
        let control = Arc::new(Checkpoints::new(if is_a {
            cancel_body.unwrap_or(usize::MAX)
        } else {
            usize::MAX
        }));
        let first = work.check_controlled(
            class.symbol,
            &mut store,
            defs,
            &packages,
            &mut arena,
            NoResolver,
            control.clone(),
        );
        if is_a {
            measured = control.calls.load(Ordering::Relaxed);
        }
        let check = if is_a && cancel_body.is_some() {
            let interrupted = first.unwrap_err();
            assert!(interrupted.partial.body.as_ref().unwrap_err().is_empty());
            let (partial, reports) = interrupted.partial.into_parts();
            assert!(reports.errors.is_empty());
            let good = class.methods().next().unwrap();
            let CheckedClassBody::Partial(ref partial_data) = partial else {
                panic!("retained earlier good member")
            };
            let root = partial_data
                .bindings()
                .get(file.source(), good.tree)
                .unwrap();
            assert!(arena.try_get(root).is_some());
            let mut retained = CheckedClassBodies::default();
            retained.record(partial).unwrap();
            assert!(matches!(
                retained.complete(class.symbol),
                Err(CheckedBodyError::Partial(_))
            ));
            work.check_controlled(
                class.symbol,
                &mut store,
                defs,
                &packages,
                &mut arena,
                NoResolver,
                fresh(),
            )
            .unwrap()
        } else {
            first.unwrap()
        };
        let (body, report) = check.into_parts();
        assert!(report.errors.is_empty());
        bodies.record(body).unwrap();
    }
    let index = ResolvedMemberIndex::build_with_headers_controlled(
        &sources,
        &bodies,
        &bindings,
        &arena,
        &store,
        fresh().as_ref(),
    )
    .unwrap();
    for file in &files {
        let text = inputs[file.source().index() as usize].1;
        let at = text.find("value()").unwrap() as u32;
        let site = index.symbol_at(file.source(), at).unwrap();
        assert_eq!(site.target.source, file.source());
        assert_eq!(
            &*index.symbol_info_at(file.source(), at).unwrap().1.name,
            "value"
        );
    }
    let classes = sources
        .classes()
        .map(|(file, class)| {
            JvmClassPlanner::new(&store, file.ast(), file.index())
                .with_header_bindings(&arena, &bindings)
                .plan_typed_class(class, &arena, bodies.complete(class.symbol).unwrap())
                .unwrap()
        })
        .collect();
    let plan = JvmCompilationUnit {
        store: &store,
        typed_ast: &arena,
        classes,
    };
    let prepared = plan.prepare_emission(&defs).unwrap();
    let (mut artifacts, _) = super::emit_batch(&prepared, &plan.classes, 1);
    artifacts.sort_by(|a, b| a.internal_name().cmp(b.internal_name()));
    (artifacts, measured)
}

#[test]
fn controlled_compilation_retries_match_fresh_artifacts_and_execute_on_jvm_in_both_orders() {
    for reverse in [false, true] {
        let (fresh, checkpoints) = compile(reverse, None, false);
        assert!(checkpoints > 5);
        let (retry, _) = compile(reverse, Some(checkpoints - 1), true);
        assert_eq!(
            fresh
                .iter()
                .map(|a| (a.internal_name(), a.bytes()))
                .collect::<Vec<_>>(),
            retry
                .iter()
                .map(|a| (a.internal_name(), a.bytes()))
                .collect::<Vec<_>>()
        );
        assert_eq!(
            super::run_java_client(
                &format!("cancel-retry-{reverse}"),
                "CancellationClient",
                &retry
            )
            .lines()
            .collect::<Vec<_>>(),
            ["40", "7"]
        );
    }
}
