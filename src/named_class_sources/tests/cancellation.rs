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
fn snapshot(sources: &NamedClassSources<'_>, store: &SemanticStore) -> Vec<String> {
    let mut result = Vec::new();
    for file in sources.files() {
        assert!(std::ptr::eq(file, sources.file(file.source()).unwrap()));
        result.push(format!("{:?}", file.source()));
    }
    for (file, class) in sources.classes() {
        let found = sources.class(class.symbol).unwrap();
        assert!(std::ptr::eq(found.0, file) && std::ptr::eq(found.1, class));
        for symbol in std::iter::once(class.symbol)
            .chain(std::iter::once(class.constructor))
            .chain(class.constructor_fields.iter().copied())
            .chain(class.members.iter().map(|m| m.symbol()))
        {
            let declaration = sources.declaration(symbol).unwrap();
            assert!(std::ptr::eq(declaration.0, file));
            assert_eq!(declaration.1.class, class.symbol);
            result.push(format!(
                "{:?}",
                sources.declarations().signature_declaration(symbol, store)
            ));
        }
    }
    result
}

#[test]
fn every_collection_checkpoint_keeps_files_store_and_prior_indexes_unchanged() {
    let mut store = SemanticStore::new();
    let mut packages = Packages::new();
    let a = named(
        42,
        "class A(val seed: Int) { var count: Int = 0; def value(n: Int): Int = n }; class AA",
        &mut store,
        &mut packages,
    );
    let b = named(
        2,
        "class B(val seed: Int) { def value(): Int = 7 }",
        &mut store,
        &mut packages,
    );
    let empty = named(9, "", &mut store, &mut packages);
    let checkpoint = store.checkpoint();
    let package_mark = packages.mark();
    let before = format!(
        "{a:?};{b:?};{empty:?};{:?};{:?}",
        store.symbols, store.scopes
    );
    for files in [vec![], vec![&a, &empty, &b], vec![&b, &empty, &a]] {
        let previous = NamedClassSources::new(files.iter().copied(), &store).unwrap();
        let expected = snapshot(&previous, &store);
        let probe = Budget::new(usize::MAX);
        let complete =
            NamedClassSources::new_controlled(files.iter().copied(), &store, &probe).unwrap();
        assert_eq!(snapshot(&complete, &store), expected);
        for allowed in 0..probe.calls.load(Ordering::Relaxed) {
            assert!(
                matches!(
                    NamedClassSources::new_controlled(
                        files.iter().copied(),
                        &store,
                        &Budget::new(allowed)
                    ),
                    Err(AnalysisError::Cancelled(AnalysisCancelled))
                ),
                "budget={allowed}"
            );
            assert_eq!(store.checkpoint(), checkpoint);
            assert_eq!(packages.mark(), package_mark);
            assert_eq!(
                format!(
                    "{a:?};{b:?};{empty:?};{:?};{:?}",
                    store.symbols, store.scopes
                ),
                before
            );
            assert_eq!(snapshot(&previous, &store), expected);
            let retry = NamedClassSources::new_controlled(
                files.iter().copied(),
                &store,
                &CancellationToken::new(),
            )
            .unwrap();
            assert_eq!(snapshot(&retry, &store), expected);
        }
    }
}

#[test]
fn errors_keep_identity_and_precedence_and_a_final_interruption_is_not_a_source_failure() {
    let mut store = SemanticStore::new();
    let mut packages = Packages::new();
    let a = named(4, "class A(val seed: Int)", &mut store, &mut packages);
    let b = named(7, "class B", &mut store, &mut packages);
    let empty = named(9, "", &mut store, &mut packages);
    let field = a.classes()[0].constructor_fields[0];
    // Authentic same-session IDs but a field owned by another canonical class.
    store.symbols.get_mut(field).owner = Some(b.classes()[0].symbol);
    for (files, expected) in [
        (
            vec![&a, &b],
            NamedClassSourcesError::Declaration(SourceDeclarationIndexError::InvalidDeclaration(
                field,
            )),
        ),
        (
            vec![&a, &empty, &empty],
            NamedClassSourcesError::DuplicateSource(empty.source()),
        ),
    ] {
        assert_eq!(
            NamedClassSources::new(files.iter().copied(), &store).unwrap_err(),
            expected
        );
        let probe = Budget::new(usize::MAX);
        assert_eq!(
            NamedClassSources::new_controlled(files.iter().copied(), &store, &probe).unwrap_err(),
            AnalysisError::Failed(expected)
        );
        assert!(matches!(
            NamedClassSources::new_controlled(
                files.iter().copied(),
                &store,
                &Budget::new(probe.calls.load(Ordering::Relaxed) - 1)
            ),
            Err(AnalysisError::Cancelled(AnalysisCancelled))
        ));
    }
}

struct TrackedInput<'a> {
    entered: &'a AtomicUsize,
}
impl<'a> IntoIterator for TrackedInput<'a> {
    type Item = &'a NamedClassSource;
    type IntoIter = std::iter::Empty<&'a NamedClassSource>;
    fn into_iter(self) -> Self::IntoIter {
        self.entered.fetch_add(1, Ordering::Relaxed);
        std::iter::empty()
    }
}
#[test]
fn cancelled_entry_does_not_enter_the_caller_input() {
    let entered = AtomicUsize::new(0);
    let token = CancellationToken::new();
    token.cancel();
    assert!(matches!(
        NamedClassSources::new_controlled(
            TrackedInput { entered: &entered },
            &SemanticStore::new(),
            &token
        ),
        Err(AnalysisError::Cancelled(_))
    ));
    assert_eq!(entered.load(Ordering::Relaxed), 0);
}
