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

#[test]
fn applied_field_and_local_annotations_preserve_each_nested_type_and_role() {
    let text = "class Use(input: Box[Box[Item]]) { val field: Box[Box[Item]] = input; def copy(x: Box[Box[Item]]): Box[Box[Item]] = { var local: Box[Box[Item]] = x; local } }";
    for reverse in [false, true] {
        let (index, errors) = check_values("class Item; class Box[T](val value: T)", text, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let source = SourceId::from_index(2);
        for declaration in ["field:", "local:"] {
            let start = text.find(declaration).unwrap();
            let first = start + text[start..].find("Box").unwrap();
            let references = [first, first + 4, first + 8]
                .map(|at| index.type_reference_at(source, at as u32).unwrap());
            assert_eq!(references[0].role, references[1].role);
            assert_eq!(references[0].role, references[2].role);
            assert_eq!(references[0].symbol, references[1].symbol);
            assert_ne!(references[0].symbol, references[2].symbol);
            assert!(
                references
                    .iter()
                    .all(|r| r.target.unwrap().source == SourceId::from_index(7))
            );
            let crate::SourceTypeKind::Applied { arguments, .. } = &references[0].ty.kind else {
                panic!()
            };
            assert_eq!(arguments[0], references[1].ty);
            let crate::SourceTypeKind::Applied { arguments, .. } = &references[1].ty.kind else {
                panic!()
            };
            assert_eq!(arguments[0], references[2].ty);
            let symbol = index.symbol_at(source, start as u32).unwrap().symbol;
            assert!(match references[0].role {
                crate::TypeReferenceRole::Field { field, .. } =>
                    declaration == "field:" && field == symbol,
                crate::TypeReferenceRole::Local { local, .. } =>
                    declaration == "local:" && local == symbol,
                _ => false,
            });
        }
        for token in ["Box", "Item"] {
            let symbol = index
                .type_reference_at(source, text.find(token).unwrap() as u32)
                .unwrap()
                .symbol;
            let expected = text
                .match_indices(token)
                .map(|(i, _)| i as u32)
                .collect::<Vec<_>>();
            assert_eq!(
                index
                    .references_to(symbol)
                    .iter()
                    .filter(|s| s.source() == source)
                    .map(|s| s.span().range().start())
                    .collect::<Vec<_>>(),
                expected
            );
        }
    }
}

#[test]
fn value_annotations_keep_class_and_shadowing_method_type_parameters_distinct() {
    let text = "class Use[T](x: T) { val field: T = x; def copy[T](y: T): T = { val field: T = y; field } }";
    for reverse in [false, true] {
        let (index, errors) = check_values("class Other", text, reverse);
        // Constructor and class copies of T remain outside field-initializer
        // conformance support. The completed field annotation is independent
        // of that failure, and the shadowing method must still commit.
        let [diagnostic] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        let crate::SemanticIssue::Typing(report) = &diagnostic.issue else {
            panic!()
        };
        assert!(matches!(
            report.error(),
            crate::typer::TyperError::ExpectedExpressionConformanceUnsupported { .. }
        ));
        let source = SourceId::from_index(2);
        let outer = index
            .type_parameter_at(source, text.find("[T]").unwrap() as u32 + 1)
            .unwrap();
        let inner = index
            .type_parameter_at(source, text.find("copy[T]").unwrap() as u32 + 5)
            .unwrap();
        assert_ne!(outer.symbol, inner.symbol);
        for (start, parameter) in [
            (text.find("field: T").unwrap(), outer),
            (text.rfind("field: T").unwrap(), inner),
        ] {
            let reference = index.type_reference_at(source, start as u32 + 7).unwrap();
            assert_eq!(reference.symbol, parameter.symbol);
            assert_eq!(reference.owner, Some(parameter.owner));
            assert_eq!(reference.target, Some(parameter.target));
            assert_eq!(
                index
                    .type_parameter_at(source, start as u32 + 7)
                    .unwrap()
                    .symbol,
                parameter.symbol
            );
        }
    }
}

#[test]
fn value_annotations_keep_builtin_types_and_exact_backticked_utf8_tokens() {
    let text = "class Use(input: `Café`) { /* 😀 */ val field: `Café` = input; val number: Int = 1; def copy(): `Café` = { var local: `Café` = input; local } }";
    for reverse in [false, true] {
        let (index, errors) = check_values("class `Café`", text, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let source = SourceId::from_index(2);
        for at in [
            text.find("field: `Café`").unwrap() + 7,
            text.find("local: `Café`").unwrap() + 7,
        ] {
            let reference = index.type_reference_at(source, at as u32).unwrap();
            let range = reference.origin.span().range();
            assert_eq!(
                &text[range.start() as usize..range.end() as usize],
                "`Café`"
            );
            assert!(index.type_reference_at(source, range.end()).is_none());
            assert_eq!(reference.ty.as_named().unwrap().name.as_ref(), "Café");
        }
        let builtin = index
            .type_reference_at(source, text.find("Int").unwrap() as u32)
            .unwrap();
        assert_eq!(builtin.ty.as_named().unwrap().name.as_ref(), "Int");
        assert_eq!(builtin.target, None);
    }
}
