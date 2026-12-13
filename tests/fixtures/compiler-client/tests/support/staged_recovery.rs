//! Post-commit retry through the single dotty dependency, with real JVM siblings.
use super::*;
use dotty::{
    AnalysisCancelled, AnalysisControl, CancellationToken, ClassPreparation, IncompleteCallIndex,
};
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
#[test]
fn recovered_projection_retries_and_independent_classes_execute_in_both_source_orders() {
    for reverse in [false, true] {
        for broken in [true, false] {
            let expression = if broken { "only(7," } else { "only(7, 8)" };
            let model = format!(
                "package demo\nclass A {{ def value(): Int = 40 }}\nclass Editing {{\n def only(n: Int, tail: Int): Int = n\n def editing(): Int = /* 😀 */ {expression}\n}}"
            );
            let mut inputs = [
                (SourceId::from_index(7), "Model.scala", model.as_str()),
                (
                    SourceId::from_index(2),
                    "B.scala",
                    "package demo\nclass B { def value(): Int = 7 }",
                ),
            ];
            if reverse {
                inputs.reverse();
            }
            let mut store = SemanticStore::new();
            let defs = Definitions::bootstrap(&mut store);
            let mut packages = Packages::new();
            let mut units = Vec::new();
            for (source, filename, text) in inputs {
                let named = dotty::parse_source(source, text, Default::default())
                    .unwrap()
                    .bind(&mut store.names)
                    .name_recovering_calls_controlled(
                        filename,
                        &mut store,
                        &mut packages,
                        &CancellationToken::new(),
                    )
                    .unwrap();
                let reports = named.syntax_diagnostics().to_vec();
                let original = named.syntax() as *const _;
                let probe = Budget::new(usize::MAX);
                let _classes = dotty::source_declarations::source_classes_controlled(
                    &named.syntax().ast,
                    named.syntax().root,
                    named.source(),
                    named.index(),
                    &store,
                    &probe,
                )
                .unwrap();
                let before = store.checkpoint();
                // Stop when raw projection is complete and recovery selection starts.
                let failure = ClassPreparation::from_named_controlled(
                    named,
                    &store,
                    &Budget::new(probe.calls.load(Ordering::Relaxed)),
                )
                .unwrap_err();
                assert_eq!(failure.error, AnalysisCancelled);
                assert_eq!(failure.named.syntax_diagnostics(), reports);
                assert!(std::ptr::eq(original, failure.named.syntax()));
                assert_eq!(store.checkpoint(), before);
                let (unit, diagnostics) = ClassPreparation::from_named_controlled(
                    *failure.named,
                    &store,
                    &CancellationToken::new(),
                )
                .unwrap()
                .into_parts();
                let unit = unit.unwrap();
                assert!(std::ptr::eq(original, unit.named().syntax()));
                assert_eq!(diagnostics.len(), reports.len());
                assert_eq!(
                    unit.recovered_bodies().len(),
                    usize::from(broken && source == SourceId::from_index(7))
                );
                for record in unit.recovered_bodies() {
                    assert!(unit.index().body_is_unavailable(record.declaration.symbol));
                }
                units.push(unit);
            }
            let sources = NamedClassSources::new(&units, &store).unwrap();
            let headers = complete_signatures(&units, &mut store, defs, &packages).unwrap();
            let (output, bodies) = type_bodies(&sources, &mut store, defs, &packages, headers);
            let artifacts = {
                let mut classes = Vec::new();
                for (file, class) in sources.classes() {
                    match bodies.complete(class.symbol) {
                        Ok(body) => classes.push(
                            JvmClassPlanner::new(&store, file.ast(), file.index())
                                .with_header_bindings(&output.arena, &output.bindings)
                                .plan_typed_class(class, &output.arena, body)
                                .unwrap(),
                        ),
                        Err(error) => {
                            assert!(broken);
                            assert_eq!(error, CheckedBodyError::Partial(class.symbol));
                        }
                    }
                }
                let plan = JvmCompilationUnit {
                    store: &store,
                    typed_ast: &output.arena,
                    classes,
                };
                let prepared = plan.prepare_emission(&defs).unwrap();
                emit_batch(&prepared, &plan.classes, 1).0
            };
            assert_eq!(
                artifacts
                    .iter()
                    .any(|a| a.internal_name() == "demo/Editing"),
                !broken
            );
            let pending = IncompleteCallIndex::from_named_sources_controlled(
                &sources,
                store,
                defs,
                packages,
                Arc::new(CancellationToken::new()),
            )
            .unwrap();
            let at = (model.find(expression).unwrap() + expression.len()) as u32;
            if broken {
                let view = pending.at(SourceId::from_index(7), at).unwrap();
                assert_eq!(view.candidates.len(), 1);
                assert_eq!(view.candidates[0].active_parameter, Some(1));
                assert_eq!(&*view.candidates[0].parameters[1].name, "tail");
            } else {
                assert!(pending.at(SourceId::from_index(7), at).is_none());
            }
            assert_eq!(
                run_java_client(
                    &format!("staged-recovery-{reverse}-{broken}"),
                    "CancellationClient",
                    &artifacts
                )
                .lines()
                .collect::<Vec<_>>(),
                ["40", "7"]
            );
        }
    }
}
