use super::*;
use crate::core::Packages;
use crate::{
    AnalysisCancelled, AnalysisControl, AnalysisError, CancellationToken, NamedClassSource,
};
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
fn named(store: &mut SemanticStore) -> NamedClassSource {
    crate::parse_source(SourceId::from_index(7),
        "class A(val seed: Int) { var count: Int = 0; def value(n: Int): Int = n }; class B(val seed: Int) { def value(): Int = 7 }",
        Default::default()).unwrap().bind(&mut store.names)
        .name("Both.scala", store, &mut Packages::new()).unwrap().into_classes(store).unwrap()
}
fn snapshot(
    index: &SourceDeclarationIndex,
    classes: &[&SourceClass],
    store: &SemanticStore,
) -> Vec<String> {
    classes
        .iter()
        .flat_map(|class| {
            std::iter::once(class.symbol)
                .chain(std::iter::once(class.constructor))
                .chain(class.constructor_fields.iter().copied())
                .chain(class.members.iter().map(|m| m.symbol()))
        })
        .map(|symbol| {
            format!(
                "{:?}:{:?}",
                index.get(symbol),
                index.signature_declaration(symbol, store)
            )
        })
        .collect()
}

#[test]
fn every_declaration_index_checkpoint_preserves_sources_store_and_previous_index() {
    let mut store = SemanticStore::new();
    let file = named(&mut store);
    let before = store.checkpoint();
    let data = format!("{file:?};{:?};{:?}", store.symbols, store.scopes);
    for classes in [
        vec![],
        file.classes().iter().collect(),
        file.classes().iter().rev().collect(),
    ] {
        let previous =
            SourceDeclarationIndex::from_classes(&store, classes.iter().copied()).unwrap();
        let expected = snapshot(&previous, &classes, &store);
        let probe = Budget::new(usize::MAX);
        let complete = SourceDeclarationIndex::from_classes_controlled(
            &store,
            classes.iter().copied(),
            &probe,
        )
        .unwrap();
        assert_eq!(snapshot(&complete, &classes, &store), expected);
        for allowed in 0..probe.calls.load(Ordering::Relaxed) {
            assert!(
                matches!(
                    SourceDeclarationIndex::from_classes_controlled(
                        &store,
                        classes.iter().copied(),
                        &Budget::new(allowed)
                    ),
                    Err(AnalysisError::Cancelled(AnalysisCancelled))
                ),
                "budget={allowed}"
            );
            assert_eq!(store.checkpoint(), before);
            assert_eq!(
                format!("{file:?};{:?};{:?}", store.symbols, store.scopes),
                data
            );
            assert_eq!(snapshot(&previous, &classes, &store), expected);
            let retry = SourceDeclarationIndex::from_classes_controlled(
                &store,
                classes.iter().copied(),
                &CancellationToken::new(),
            )
            .unwrap();
            assert_eq!(snapshot(&retry, &classes, &store), expected);
        }
        for class in &classes {
            let declaration = complete.get(class.constructor_fields[0]).unwrap();
            assert_eq!(
                (declaration.source, declaration.class, declaration.kind),
                (file.source(), class.symbol, SymbolKind::Field)
            );
        }
    }
}

#[test]
fn validation_errors_remain_typed_and_final_cancellation_wins_over_a_rejection() {
    let mut store = SemanticStore::new();
    let file = named(&mut store);
    let original = &file.classes()[0];
    let mut class = SourceClass {
        symbol: original.symbol,
        tree: original.tree,
        constructor: original.constructor,
        constructor_fields: original.constructor_fields.clone(),
        parents: original.parents.clone(),
        members: original.members.clone(),
    };
    for duplicate in [false, true] {
        let expected = if duplicate {
            class.members.push(class.members[0]);
            SourceDeclarationIndexError::DuplicateDeclaration(class.members[0].symbol())
        } else {
            class.constructor_fields.push(class.constructor);
            SourceDeclarationIndexError::InvalidDeclaration(class.constructor)
        };
        let ordinary = SourceDeclarationIndex::from_classes(&store, [&class]).unwrap_err();
        assert_eq!(ordinary, expected);
        let probe = Budget::new(usize::MAX);
        assert_eq!(
            SourceDeclarationIndex::from_classes_controlled(&store, [&class], &probe).unwrap_err(),
            AnalysisError::Failed(expected)
        );
        assert!(matches!(
            SourceDeclarationIndex::from_classes_controlled(
                &store,
                [&class],
                &Budget::new(probe.calls.load(Ordering::Relaxed) - 1)
            ),
            Err(AnalysisError::Cancelled(AnalysisCancelled))
        ));
        if duplicate {
            class.members.pop();
        } else {
            class.constructor_fields.pop();
        }
    }
}

struct TrackedInput<'a> {
    classes: &'a [SourceClass],
    entered: &'a AtomicUsize,
}
impl<'a> IntoIterator for TrackedInput<'a> {
    type Item = &'a SourceClass;
    type IntoIter = std::slice::Iter<'a, SourceClass>;
    fn into_iter(self) -> Self::IntoIter {
        self.entered.fetch_add(1, Ordering::Relaxed);
        self.classes.iter()
    }
}
#[test]
fn entry_cancellation_does_not_enter_the_caller_iterator() {
    let entered = AtomicUsize::new(0);
    let token = CancellationToken::new();
    token.cancel();
    assert!(matches!(
        SourceDeclarationIndex::from_classes_controlled(
            &SemanticStore::new(),
            TrackedInput {
                classes: &[],
                entered: &entered
            },
            &token
        ),
        Err(AnalysisError::Cancelled(_))
    ));
    assert_eq!(entered.load(Ordering::Relaxed), 0);
}
