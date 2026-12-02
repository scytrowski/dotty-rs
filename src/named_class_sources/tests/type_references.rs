use super::*;
use crate::{ResolvedMemberIndex, TypeReferenceRole};

#[test]
fn simple_type_references_retain_identity_roles_and_builtin_types_after_arena_release() {
    let text = "class Use(seed: Item) { def copy(x: Item, n: Int): Item = x }";
    for reverse in [false, true] {
        let (index, source, item, ctor, method, integer) = {
            let mut store = SemanticStore::new();
            let defs = Definitions::bootstrap(&mut store);
            let mut packages = Packages::new();
            let provider = named(7, "class Item", &mut store, &mut packages);
            let caller = named(2, text, &mut store, &mut packages);
            let sources = NamedClassSources::new(
                if reverse {
                    [&caller, &provider]
                } else {
                    [&provider, &caller]
                },
                &store,
            )
            .unwrap();
            let arena = prepare_bodies(&sources, &mut store, defs, &packages);
            let class = &caller.classes()[0];
            (
                ResolvedMemberIndex::build(&sources, &Default::default(), &arena, &store),
                caller.source(),
                provider.classes()[0].symbol,
                class.constructor,
                class.methods().next().unwrap().symbol,
                defs.int,
            )
        };
        for (i, (at, _)) in text.match_indices("Item").enumerate() {
            let reference = index.type_reference_at(source, at as u32).unwrap();
            assert_eq!(reference.symbol, item);
            assert_eq!(reference.target.unwrap().source, SourceId::from_index(7));
            assert_eq!(&*reference.ty.as_named().unwrap().name, "Item");
            assert_eq!(reference.origin.span().range().end(), at as u32 + 4);
            assert!(index.type_reference_at(source, at as u32 + 4).is_none());
            assert!(match reference.role {
                TypeReferenceRole::ConstructorParameter { constructor, .. } =>
                    i == 0 && constructor == ctor,
                TypeReferenceRole::MethodParameter { method: m, .. } => i == 1 && m == method,
                TypeReferenceRole::MethodResult { method: m } => i == 2 && m == method,
            });
        }
        let builtin = index
            .type_reference_at(source, text.find("Int").unwrap() as u32)
            .unwrap();
        assert_eq!(builtin.ty.ty, integer);
        assert!(builtin.target.is_none());
    }
}
