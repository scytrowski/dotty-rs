use super::*;

pub(super) const SCALA: &str = "package scala\nclass Function0[R]; class Function1[A, R]; class Function2[A, B, R]; class Function4[A, B, C, D, R]; class Tuple2[A, B]; class Tuple4[A, B, C, D]";
pub(super) const MODEL: &str = "package model\nclass A; class B; class C; class D; class Box[T]";

pub(super) fn check_shapes(
    text: &str,
    reverse: bool,
) -> (crate::ResolvedMemberIndex, Vec<crate::SemanticDiagnostic>) {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut files = [(9, SCALA), (7, MODEL), (2, text)];
    if reverse {
        files.reverse();
    }
    let units: Vec<_> = files
        .into_iter()
        .map(|(id, text)| named(id, text, &mut store, &mut packages))
        .collect();
    let sources = NamedClassSources::new(&units, &store).unwrap();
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
    let mut errors: Vec<_> = signatures
        .failures
        .into_iter()
        .map(|f| f.into_semantic_diagnostic(&sources))
        .collect();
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
fn ordinary_function_annotations_project_each_written_component_without_arrow_symbols() {
    let text = "package model\nclass Use { def zero(f: () => model.A): Int = 1; def one(f: model.A => model.B): Int = 1; def four(f: (model.A, model.B, model.C, model.D) => model.A): Int = 1; def named(f: (x: model.A) => model.B): Int = 1; def nested(f: (model.A => model.B) => (model.C => model.D)): Int = 1; def applied(f: Box[model.A => model.B]): Int = 1; def mixed(f: (model.A | model.B) => (model.C & model.D)): Int = 1 }";
    for reverse in [false, true] {
        let (index, errors) = check_shapes(text, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let source = SourceId::from_index(2);
        for name in ["A", "B", "C", "D"] {
            let symbol = index
                .symbol_at(
                    SourceId::from_index(7),
                    MODEL.find(&format!("class {name}")).unwrap() as u32 + 6,
                )
                .unwrap()
                .symbol;
            let expected: Vec<_> = text
                .match_indices(&format!("model.{name}"))
                .map(|(at, _)| at as u32 + 6)
                .collect();
            for &at in &expected {
                let r = index
                    .type_reference_at(source, at)
                    .expect("missing function component");
                assert_eq!(r.symbol, symbol);
                assert_eq!(r.ty.as_named().unwrap().symbol, symbol);
                assert_eq!(r.target.unwrap().source, SourceId::from_index(7));
                assert!(matches!(
                    r.role,
                    crate::TypeReferenceRole::MethodParameter { .. }
                ));
                assert_eq!(
                    r.origin.span().range(),
                    crate::core::TextRange::new(at, at + 1).unwrap()
                );
            }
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
        for (at, _) in text.match_indices("=>") {
            assert!(index.symbol_at(source, at as u32).is_none());
            assert!(index.type_reference_at(source, at as u32).is_none());
        }
        let named = text.find("x: model.A").unwrap() as u32;
        assert!(index.symbol_at(source, named).is_none());
        let at = text.find("model.A => model.B").unwrap() as u32 + 6;
        assert_eq!(
            index.type_reference_at(source, at).unwrap().role,
            index.type_reference_at(source, at + 11).unwrap().role
        );
        let at = text.find("Box[").unwrap() as u32;
        let crate::SourceTypeKind::Applied { arguments, .. } =
            &index.type_reference_at(source, at).unwrap().ty.kind
        else {
            panic!()
        };
        let crate::SourceTypeKind::Applied {
            constructor,
            arguments,
        } = &arguments[0].kind
        else {
            panic!()
        };
        assert_eq!(constructor.as_named().unwrap().name.as_ref(), "Function1");
        assert_eq!(arguments.len(), 2);
        for name in ["Function0", "Function1", "Function2", "Function4"] {
            let at = SCALA.find(name).unwrap() as u32;
            let symbol = index.symbol_at(SourceId::from_index(9), at).unwrap().symbol;
            assert!(index.references_to(symbol).is_empty());
        }
    }
}

#[test]
fn tuple_and_contextual_components_keep_order_and_containing_annotation_roles() {
    let text = "package model\nclass Use(input: model.A => model.B, pair: (model.A, model.B)) { val field: model.A => model.B = input; val tuple: (model.A, model.B) = pair; def copy(x: model.A => model.B): model.A => model.B = { var local: model.A => model.B = x; local }; def four(x: (model.A, model.B, model.C, model.D)): Int = 1; def context(x: (model.A, model.B) ?=> model.C): Int = 1; def named(x: (a: model.A) ?=> model.B): Int = 1; def nested(x: ((model.A, model.B), Box[model.C => model.D])): Int = 1; def upper[T <: (model.A => model.B)](x: T): Int = 1 }";
    for reverse in [false, true] {
        let (index, errors) = check_shapes(text, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let source = SourceId::from_index(2);
        for name in ["A", "B", "C", "D"] {
            let symbol = index
                .symbol_at(
                    SourceId::from_index(7),
                    MODEL.find(&format!("class {name}")).unwrap() as u32 + 6,
                )
                .unwrap()
                .symbol;
            let expected: Vec<_> = text
                .match_indices(&format!("model.{name}"))
                .map(|(at, _)| at as u32 + 6)
                .collect();
            for &at in &expected {
                let r = index
                    .type_reference_at(source, at)
                    .unwrap_or_else(|| panic!("missing {name} at {at}"));
                assert_eq!(r.symbol, symbol);
                assert_eq!(r.ty.as_named().unwrap().symbol, symbol);
                assert_eq!(r.target.unwrap().source, SourceId::from_index(7));
                assert_eq!(index.symbol_at(source, at).unwrap().symbol, symbol);
            }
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
        for (needle, role) in [
            ("input:", "constructor"),
            ("field:", "field"),
            ("local:", "local"),
            ("T <:", "upper"),
            ("context(", "parameter"),
        ] {
            let start = text.find(needle).unwrap();
            let at = start + text[start..].find("model.A").unwrap() + 6;
            assert!(
                match index.type_reference_at(source, at as u32).unwrap().role {
                    crate::TypeReferenceRole::ConstructorParameter { .. } => role == "constructor",
                    crate::TypeReferenceRole::Field { .. } => role == "field",
                    crate::TypeReferenceRole::Local { .. } => role == "local",
                    crate::TypeReferenceRole::UpperBound { .. } => role == "upper",
                    crate::TypeReferenceRole::MethodParameter { .. } => role == "parameter",
                    _ => false,
                }
            );
        }
        let method = index
            .symbol_info_at(source, text.find("context(").unwrap() as u32)
            .unwrap()
            .1;
        let crate::SourceSymbolSignature::Method { clauses, .. } = &method.signature else {
            panic!()
        };
        let crate::SourceTypeKind::Applied {
            constructor,
            arguments,
        } = &clauses[0].parameters[0].ty.kind
        else {
            panic!()
        };
        assert_eq!(
            constructor.as_named().unwrap().name.as_ref(),
            "ContextFunction2"
        );
        assert_eq!(arguments.len(), 3);
        for (at, ch) in text
            .char_indices()
            .filter(|(_, c)| matches!(c, '(' | ')' | ',' | '?' | '=' | '>'))
        {
            assert!(
                index.type_reference_at(source, at as u32).is_none(),
                "{ch} at {at}"
            );
        }
    }
}
