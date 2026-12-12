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
fn named(text: &str, store: &mut SemanticStore) -> NamedSource {
    crate::parse_source(SourceId::from_index(7), text, Default::default())
        .unwrap()
        .bind(&mut store.names)
        .name("A.scala", store, &mut Packages::new())
        .unwrap()
}
const TEXT: &str = "class A(val seed: Int) { val hidden = 1; def take(x: Int): Int = x }; trait T; class Bad { def f() = 1; f() }; class B";

#[test]
fn every_projection_checkpoint_returns_the_exact_named_file_for_same_session_retry() {
    for strict in [false, true] {
        for text in ["", TEXT] {
            let mut store = SemanticStore::new();
            let probe = named(text, &mut store);
            let counter = Budget::new(usize::MAX);
            if strict {
                let _ = probe.into_classes_controlled(&store, &counter);
            } else {
                let complete = probe.project_classes_controlled(&store, &counter).unwrap();
                assert_eq!(
                    complete.rejections.len(),
                    if text.is_empty() { 0 } else { 2 }
                );
            }
            for allowed in 0..counter.calls.load(Ordering::Relaxed) {
                let mut store = SemanticStore::new();
                let file = named(text, &mut store);
                let original = Arc::clone(&file.syntax);
                let original_index = format!("{:?}", file.index());
                let before = format!("{:?};{:?}", store.symbols, store.scopes);
                let failure = if strict {
                    file.into_classes_controlled(&store, &Budget::new(allowed))
                        .unwrap_err()
                } else {
                    file.project_classes_controlled(&store, &Budget::new(allowed))
                        .unwrap_err()
                };
                assert_eq!(failure.error, AnalysisError::Cancelled(AnalysisCancelled));
                assert!(Arc::ptr_eq(&original, &failure.named.syntax));
                assert_eq!(format!("{:?}", failure.named.index()), original_index);
                assert_eq!(format!("{:?};{:?}", store.symbols, store.scopes), before);
                if strict {
                    let retry = failure
                        .named
                        .into_classes_controlled(&store, &CancellationToken::new());
                    if text.is_empty() {
                        assert!(retry.unwrap().classes().is_empty());
                    } else {
                        assert!(matches!(
                            retry.unwrap_err().error,
                            AnalysisError::Failed(DeclarationError::Unsupported { .. })
                        ));
                    }
                } else {
                    let retry = failure
                        .named
                        .project_classes_controlled(&store, &CancellationToken::new())
                        .unwrap();
                    assert!(Arc::ptr_eq(&original, &retry.file.named.syntax));
                    let TreeKind::PackageDef(package) = &original.ast.get(original.root).kind
                    else {
                        panic!()
                    };
                    if text.is_empty() {
                        assert!(retry.file.classes().is_empty());
                        assert!(retry.rejections.is_empty());
                    } else {
                        assert_eq!(
                            retry
                                .file
                                .classes()
                                .iter()
                                .map(|c| c.tree)
                                .collect::<Vec<_>>(),
                            [package.stats[0], package.stats[3]]
                        );
                        let ranges = retry
                            .rejections
                            .iter()
                            .map(|d| {
                                let range = d.location.unwrap().span().range();
                                &text[range.start() as usize..range.end() as usize]
                            })
                            .collect::<Vec<_>>();
                        assert_eq!(ranges, ["trait T", "f()"]);
                    }
                }
                assert_eq!(format!("{:?};{:?}", store.symbols, store.scopes), before);
            }
        }
    }
}

#[test]
fn structural_rejection_keeps_the_named_file_and_legacy_error_type_still_works() {
    let mut store = SemanticStore::new();
    let mut file = named(TEXT, &mut store);
    file.index = Box::default();
    let original = Arc::clone(&file.syntax);
    let expected = DeclarationError::InvalidBinding {
        source: file.source(),
        tree: original.root,
    };
    let controlled = file
        .project_classes_controlled(&store, &CancellationToken::new())
        .unwrap_err();
    assert_eq!(controlled.error, AnalysisError::Failed(expected));
    assert!(Arc::ptr_eq(&original, &controlled.named.syntax));
    assert!(std::error::Error::source(&controlled).is_some());
    let legacy: ClassProjectionError = controlled.named.project_classes(&store).unwrap_err();
    assert_eq!(legacy.error, expected);
    assert!(Arc::ptr_eq(&original, &legacy.named.syntax));
}

#[test]
fn prepared_structural_failure_keeps_the_exact_declaration_report() {
    let mut store = SemanticStore::new();
    let mut file = named(TEXT, &mut store);
    file.index = Box::default();
    let expected = DeclarationError::InvalidBinding {
        source: file.source(),
        tree: file.syntax.root,
    };
    let location = expected.location(&file.syntax.ast);
    let result =
        crate::ClassPreparation::from_named_controlled(file, &store, &CancellationToken::new())
            .unwrap();
    let crate::ClassPreparation::Rejected {
        source,
        diagnostics,
    } = result
    else {
        panic!()
    };
    assert_eq!(source, expected.source_id());
    let [crate::PreparationDiagnostic::Declaration(report)] = diagnostics.as_slice() else {
        panic!()
    };
    assert_eq!(report.error, expected);
    assert_eq!(report.location, location);
}
