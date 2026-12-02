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

fn check_values(
    provider: &str,
    text: &str,
    reverse: bool,
) -> (crate::ResolvedMemberIndex, Vec<crate::SemanticDiagnostic>) {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let a = named(7, provider, &mut store, &mut packages);
    let b = named(2, text, &mut store, &mut packages);
    let sources =
        NamedClassSources::new(if reverse { [&b, &a] } else { [&a, &b] }, &store).unwrap();
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut headers = crate::ClassHeaderPhase::prepare(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    headers.complete_all();
    let headers = headers.finish();
    assert!(headers.failures.is_empty() && headers.blockages.is_empty());
    let selection = sources
        .member_signatures(headers.ready.iter().copied(), &store)
        .unwrap();
    let mut signatures = crate::MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    signatures.complete_all(crate::core::NoResolver);
    let (signatures, work) = signatures.finish_with_body_work();
    assert!(signatures.blockages.is_empty());
    let mut errors = signatures
        .failures
        .into_iter()
        .map(|f| f.into_semantic_diagnostic(&sources))
        .collect::<Vec<_>>();
    let mut bodies = crate::CheckedClassBodies::default();
    for class in headers.ready {
        let (body, report) = work.check(
            class,
            &mut store,
            defs,
            &packages,
            &mut arena,
            crate::core::NoResolver,
        );
        errors.extend(report.into_semantic_diagnostics(&sources));
        bodies.record(body).unwrap();
    }
    (
        crate::ResolvedMemberIndex::build_with_headers(
            &sources, &bodies, &bindings, &arena, &store,
        ),
        errors,
    )
}

#[test]
fn committed_val_and_var_annotations_retain_the_original_local_and_method() {
    let text = "class Use { def copy(x: Item): Item = { val value: Item = x; var state: Item = value; state = value; state } }";
    for reverse in [false, true] {
        let (index, errors) = check_values("class Item", text, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let source = SourceId::from_index(2);
        let method = index
            .symbol_at(source, text.find("copy").unwrap() as u32)
            .unwrap()
            .symbol;
        for ((start, _), name) in text.match_indices("Item").skip(2).zip(["value:", "state:"]) {
            let reference = index
                .type_reference_at(source, start as u32)
                .expect("missing local annotation");
            assert_eq!(reference.target.unwrap().source, SourceId::from_index(7));
            assert_eq!(reference.ty.as_named().unwrap().name.as_ref(), "Item");
            assert!(index.symbol_at(source, start as u32).is_some());
            assert!(
                index
                    .symbol_info_at(source, text.find("value:").unwrap() as u32)
                    .is_some()
            );
            let local = index
                .symbol_at(source, text.find(name).unwrap() as u32)
                .unwrap()
                .symbol;
            assert_eq!(
                reference.role,
                crate::TypeReferenceRole::Local { method, local }
            );
        }
    }
}
