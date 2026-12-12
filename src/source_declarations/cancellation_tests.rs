use super::*;
use crate::core::Packages;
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
fn named(text: &str, store: &mut SemanticStore) -> crate::NamedSource {
    crate::parse_source(SourceId::from_index(7), text, Default::default())
        .unwrap()
        .bind(&mut store.names)
        .name("A.scala", store, &mut Packages::new())
        .unwrap()
}
fn snapshot(classes: &[SourceClass]) -> String {
    format!("{classes:?}")
}

#[test]
fn projection_interrupts_every_checkpoint_without_mutating_named_inputs() {
    for text in [
        "",
        "class Base; class A(val seed: Int, n: Int)(var count: Int) extends Base { val hidden = 1; def take(x: Int): Int = x }; class B",
    ] {
        let mut store = SemanticStore::new();
        let named = named(text, &mut store);
        let syntax = named.syntax();
        let source = named.source();
        let ordinary =
            source_classes(&syntax.ast, syntax.root, source, named.index(), &store).unwrap();
        let expected = snapshot(&ordinary);
        let before = format!("{named:?};{:?};{:?}", store.symbols, store.scopes);
        let counter = Budget::new(usize::MAX);
        let complete = source_classes_controlled(
            &syntax.ast,
            syntax.root,
            source,
            named.index(),
            &store,
            &counter,
        )
        .unwrap();
        assert_eq!(snapshot(&complete), expected);
        for allowed in 0..counter.calls.load(Ordering::Relaxed) {
            assert!(matches!(
                source_classes_controlled(
                    &syntax.ast,
                    syntax.root,
                    source,
                    named.index(),
                    &store,
                    &Budget::new(allowed)
                ),
                Err(AnalysisError::Cancelled(AnalysisCancelled))
            ));
            assert_eq!(
                format!("{named:?};{:?};{:?}", store.symbols, store.scopes),
                before
            );
            let retry = source_classes_controlled(
                &syntax.ast,
                syntax.root,
                source,
                named.index(),
                &store,
                &CancellationToken::new(),
            )
            .unwrap();
            assert_eq!(snapshot(&retry), expected);
        }
    }
}

#[test]
fn projection_keeps_exact_typed_rejections_and_final_cancellation_precedes_them() {
    for invalid in [false, true] {
        let mut store = SemanticStore::new();
        let named = named(
            "class A; trait Unsupported; class B { def value(): Int = 7 }",
            &mut store,
        );
        let syntax = named.syntax();
        if invalid {
            let method = syntax
                .ast
                .iter()
                .find_map(|(tree, node)| {
                    matches!(&node.kind, TreeKind::DefDef(d) if d.rhs.is_some()).then_some(tree)
                })
                .unwrap();
            let symbol = named.index().symbol_at(named.source(), method).unwrap();
            store.symbols.get_mut(symbol).owner = None;
        }
        let mut ordinary_sites = Vec::new();
        let ordinary = read_source_classes(
            &syntax.ast,
            syntax.root,
            named.source(),
            named.index(),
            &store,
            |error| {
                ordinary_sites.push(error);
                Ok(())
            },
        );
        let counter = Budget::new(usize::MAX);
        let mut sites = Vec::new();
        let controlled = read_source_classes_controlled(
            &syntax.ast,
            syntax.root,
            named.source(),
            named.index(),
            &store,
            |error| {
                sites.push(error);
                Ok(())
            },
            &counter,
        );
        assert_eq!(sites, ordinary_sites);
        match (ordinary, controlled) {
            (Ok(a), Ok(b)) => assert_eq!(snapshot(&a), snapshot(&b)),
            (Err(a), Err(AnalysisError::Failed(b))) => assert_eq!(a, b),
            other => panic!("mismatched outcomes: {other:?}"),
        }
        for allowed in 0..counter.calls.load(Ordering::Relaxed) {
            assert!(matches!(
                read_source_classes_controlled(
                    &syntax.ast,
                    syntax.root,
                    named.source(),
                    named.index(),
                    &store,
                    |_| Ok(()),
                    &Budget::new(allowed)
                ),
                Err(AnalysisError::Cancelled(AnalysisCancelled))
            ));
        }
        let expected = source_classes(
            &syntax.ast,
            syntax.root,
            named.source(),
            named.index(),
            &store,
        )
        .unwrap_err();
        assert_eq!(
            source_classes_controlled(
                &syntax.ast,
                syntax.root,
                named.source(),
                named.index(),
                &store,
                &CancellationToken::new()
            )
            .unwrap_err(),
            AnalysisError::Failed(expected)
        );
    }
}

#[test]
fn parallel_read_only_projections_share_inputs_and_independent_controls() {
    let mut store = SemanticStore::new();
    let named = named(
        "class A(val seed: Int) { def value(): Int = seed }; class B",
        &mut store,
    );
    let before = format!("{:?};{:?}", store.symbols, store.scopes);
    let expected = snapshot(
        &source_classes(
            &named.syntax().ast,
            named.syntax().root,
            named.source(),
            named.index(),
            &store,
        )
        .unwrap(),
    );
    std::thread::scope(|scope| {
        let joins: Vec<_> = (0..4)
            .map(|i| {
                let named = &named;
                let store = &store;
                scope.spawn(move || {
                    source_classes_controlled(
                        &named.syntax().ast,
                        named.syntax().root,
                        named.source(),
                        named.index(),
                        store,
                        &Budget::new(if i == 0 { 0 } else { usize::MAX }),
                    )
                })
            })
            .collect();
        for (i, join) in joins.into_iter().enumerate() {
            let result = join.join().unwrap();
            if i == 0 {
                assert!(matches!(
                    result,
                    Err(AnalysisError::Cancelled(AnalysisCancelled))
                ));
            } else {
                assert_eq!(snapshot(&result.unwrap()), expected);
            }
        }
    });
    assert_eq!(format!("{:?};{:?}", store.symbols, store.scopes), before);
}
