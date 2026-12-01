use super::*;
use crate::core::{MethodKind, SymbolInfo, Type};
use crate::{CheckedClassBodies, ResolvedMemberIndex, SourceSymbolSignature};

#[test]
fn signatures_preserve_clause_binders_kinds_and_empty_lists() {
    let text = "class C { def plain: Int = 1; def empty(): Int = 1; def twice()(): Int = 1; def add(a: Int)(b: Int, c: Int)(using d: Int): Int = a + b + c + d; def legacy(implicit x: Int): Int = x }";
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let file = named(7, text, &mut store, &mut packages);
    let sources = NamedClassSources::new([&file], &store).unwrap();
    let arena = prepare_bodies(&sources, &mut store, defs, &packages);
    let index =
        ResolvedMemberIndex::build(&sources, &CheckedClassBodies::default(), &arena, &store);
    for (name, sizes, kinds) in [
        ("plain", vec![], vec![]),
        ("empty", vec![0], vec![MethodKind::Plain]),
        (
            "twice",
            vec![0, 0],
            vec![MethodKind::Plain, MethodKind::Plain],
        ),
        (
            "add",
            vec![1, 2, 1],
            vec![MethodKind::Plain, MethodKind::Plain, MethodKind::Contextual],
        ),
        ("legacy", vec![1], vec![MethodKind::Implicit]),
    ] {
        let (site, info) = index
            .symbol_info_at(file.source(), text.find(name).unwrap() as u32)
            .unwrap();
        let SourceSymbolSignature::Method {
            ty,
            clauses,
            result,
            ..
        } = &info.signature
        else {
            panic!()
        };
        assert_eq!(store.symbols.info(site.symbol), &SymbolInfo::Complete(*ty));
        assert_eq!(
            clauses
                .iter()
                .map(|c| c.parameters.len())
                .collect::<Vec<_>>(),
            sizes
        );
        assert_eq!(clauses.iter().map(|c| c.kind).collect::<Vec<_>>(), kinds);
        let mut next = *ty;
        for clause in clauses {
            assert_eq!(clause.ty, next);
            let Type::Method(method) = store.types.get(next) else {
                panic!()
            };
            next = method.result;
        }
        assert_eq!((next, result.ty), (defs.int, defs.int));
    }
}
