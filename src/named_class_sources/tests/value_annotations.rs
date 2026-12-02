use super::*;

#[test]
fn completed_field_annotations_have_type_references_without_checked_initializers() {
    let text = "class Use(input: Item) { val value: Item = input; var state: Item = input }";
    for reverse in [false, true] {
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
        let index =
            crate::ResolvedMemberIndex::build(&sources, &Default::default(), &arena, &store);
        for ((start, _), field) in text
            .match_indices("Item")
            .skip(1)
            .zip(caller.classes()[0].fields())
        {
            let reference = index
                .type_reference_at(caller.source(), start as u32)
                .expect("missing field annotation");
            assert_eq!(reference.symbol, provider.classes()[0].symbol);
            assert_eq!(
                reference.role,
                crate::TypeReferenceRole::Field {
                    class: caller.classes()[0].symbol,
                    field: field.symbol
                }
            );
            assert_eq!(reference.target.unwrap().source, provider.source());
            assert_eq!(reference.origin.span().range().start(), start as u32);
            assert_eq!(reference.ty.as_named().unwrap().symbol, reference.symbol);
        }
    }
}
