use super::*;
use crate::{CheckedClassBodies, ResolvedMemberIndex};

fn analyze(files: &[(u32, &str)]) -> ResolvedMemberIndex {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let files: Vec<_> = files
        .iter()
        .map(|&(id, text)| named(id, text, &mut store, &mut packages))
        .collect();
    let sources = NamedClassSources::new(&files, &store).unwrap();
    let mut arena = prepare_bodies(&sources, &mut store, defs, &packages);
    let mut bodies = CheckedClassBodies::default();
    for (_, class) in sources.classes() {
        let (body, report) = sources
            .check_class_body(
                class.symbol,
                &mut store,
                defs,
                &packages,
                &mut arena,
                NoResolver,
            )
            .into_parts();
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        bodies.record(body).unwrap();
    }
    ResolvedMemberIndex::build(&sources, &bodies, &arena, &store)
}

#[test]
fn explicit_generic_calls_navigate_to_the_exact_definition_and_references() {
    let provider = (
        7,
        "class Ops { def id[T](x: T): T = x }; class Other { def id[T](x: T): T = x }",
    );
    let text = "class Use { def a(o: Ops): Int = o.id[Int](42); def b(o: Ops): Int = o.id(7); def c(o: Other): Int = o.id[Int](2) }";
    for files in [[provider, (2, text)], [(2, text), provider]] {
        let index = analyze(&files);
        let source = SourceId::from_index(2);
        let calls: Vec<_> = ["id[Int](42)", "id(7)", "id[Int](2)"]
            .map(|token| {
                *index
                    .call_at(source, text.find(token).unwrap() as u32)
                    .unwrap()
            })
            .into();
        assert_eq!(calls[0].method, calls[1].method);
        assert_ne!(calls[0].method, calls[2].method);
        assert_eq!(calls[0].target.source, SourceId::from_index(7));
        assert_eq!(
            calls[0].target.name.start() as usize,
            provider.1.find("id[T]").unwrap()
        );
        assert_eq!(
            index.references_to(calls[0].method),
            [calls[0].origin, calls[1].origin]
        );
        for call in &calls {
            let (site, _) = index
                .symbol_info_at(source, call.origin.span().range().start())
                .unwrap();
            assert_eq!(site.symbol, call.method);
            assert_eq!(site.target, call.target);
            assert!(
                index
                    .call_at(source, call.origin.span().range().end())
                    .is_none()
            );
        }
    }
}
