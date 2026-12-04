//! Read-only indexing and typed cancellation using only the dotty dependency.
use dotty::core::{Definitions, Packages, SemanticStore, SourceId, SymbolKind};
use dotty::{
    AnalysisCancelled, AnalysisControl, AnalysisError, CancellationToken, NamedClassSource,
    NamedClassSources, NamedClassSourcesError, SourceDeclarationIndex, SourceDeclarationIndexError,
    parse_source,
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
fn named(
    id: u32,
    text: &str,
    store: &mut SemanticStore,
    packages: &mut Packages,
) -> NamedClassSource {
    parse_source(SourceId::from_index(id), text, Default::default())
        .unwrap()
        .bind(&mut store.names)
        .name(&format!("S{id}.scala"), store, packages)
        .unwrap()
        .into_classes(store)
        .unwrap()
}
#[test]
fn controlled_source_indexing_retries_without_renaming_and_keeps_fields_in_their_files() {
    let mut store = SemanticStore::new();
    Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let a = named(
        42,
        "class A(val seed: Int) { def value(): Int = seed }; class AA",
        &mut store,
        &mut packages,
    );
    let b = named(
        7,
        "class B(val seed: Int) { var count: Int = 0 }",
        &mut store,
        &mut packages,
    );
    let empty = named(2, "", &mut store, &mut packages);
    let before = store.checkpoint();
    let names = store
        .names
        .spellings()
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let old_data = format!("{:?};{:?}", store.symbols, store.scopes);
    for files in [[&a, &empty, &b], [&b, &empty, &a]] {
        let previous = NamedClassSources::new(files, &store).unwrap();
        let probe = Budget::new(usize::MAX);
        let complete = NamedClassSources::new_controlled(files, &store, &probe).unwrap();
        assert_eq!(
            complete
                .files()
                .map(NamedClassSource::source)
                .collect::<Vec<_>>(),
            files.map(NamedClassSource::source)
        );
        for allowed in 0..probe.calls.load(Ordering::Relaxed) {
            assert!(matches!(
                NamedClassSources::new_controlled(files, &store, &Budget::new(allowed)),
                Err(AnalysisError::Cancelled(AnalysisCancelled))
            ));
            assert_eq!(store.checkpoint(), before);
            assert_eq!(store.names.spellings().collect::<Vec<_>>(), names);
            assert_eq!(format!("{:?};{:?}", store.symbols, store.scopes), old_data);
            let retry = NamedClassSources::new_controlled(files, &store, &CancellationToken::new())
                .unwrap();
            for file in [&a, &b] {
                let class = &file.classes()[0];
                let field = class.constructor_fields[0];
                let expected = previous.declarations().get(field).unwrap();
                assert_eq!(
                    (expected.source, expected.class, expected.kind),
                    (file.source(), class.symbol, SymbolKind::Field)
                );
                assert_eq!(retry.declarations().get(field), Some(expected));
                assert_eq!(
                    retry
                        .declarations()
                        .signature_declaration(field, &store)
                        .name
                        .as_deref(),
                    Some("seed")
                );
                assert!(std::ptr::eq(retry.declaration(field).unwrap().0, file));
            }
        }
        let raw = SourceDeclarationIndex::from_classes_controlled(
            &store,
            complete.classes().map(|(_, c)| c),
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(
            raw.get(a.classes()[0].symbol),
            previous.declarations().get(a.classes()[0].symbol)
        );
    }
    assert_eq!(
        NamedClassSources::new_controlled([&empty, &a, &empty], &store, &CancellationToken::new())
            .unwrap_err(),
        AnalysisError::Failed(NamedClassSourcesError::DuplicateSource(empty.source()))
    );
    let class = &a.classes()[0];
    assert_eq!(
        SourceDeclarationIndex::from_classes_controlled(
            &store,
            [class, class],
            &CancellationToken::new()
        )
        .unwrap_err(),
        AnalysisError::Failed(SourceDeclarationIndexError::DuplicateDeclaration(
            class.symbol
        ))
    );
}
