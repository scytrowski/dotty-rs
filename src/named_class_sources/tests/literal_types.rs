use super::value_annotations::check_values;
use super::*;
use crate::{SourceLiteral, SourceSymbolSignature, SourceTypeKind};

#[test]
fn literal_declarations_fields_locals_and_checked_calls_keep_exact_owned_types() {
    let provider = "class Ops { val enabled: true = true; var count: 1 = 1; def one(value: 1): 1 = 1; def flag(value: true): true = true; def alternatives(value: 1 | 2): 1 | 2 = 1; def kinds(c: 'a', n: 1L, f: 1.0f, d: 1.0): Int = 1 }";
    let caller = "class Use { def run(o: Ops): 1 = { val local: 1 = 1; o.one(1) }; def truth(o: Ops): true = o.flag(true); def mixed(o: Ops): 1 | 2 = o.alternatives(2) }";
    for reverse in [false, true] {
        let (index, errors) = check_values(provider, caller, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let ops = SourceId::from_index(7);
        let use_file = SourceId::from_index(2);
        for (text, source, needle, expected) in [
            (provider, ops, "enabled:", SourceLiteral::Boolean(true)),
            (provider, ops, "count:", SourceLiteral::Int(1)),
            (caller, use_file, "local:", SourceLiteral::Int(1)),
        ] {
            let info = index
                .symbol_info_at(source, text.find(needle).unwrap() as u32)
                .unwrap()
                .1;
            assert!(
                matches!(&info.signature, SourceSymbolSignature::Value(ty) if ty.kind == SourceTypeKind::Literal(expected))
            );
        }
        for (needle, expected) in [
            ("one(", SourceLiteral::Int(1)),
            ("flag(", SourceLiteral::Boolean(true)),
        ] {
            let info = index
                .symbol_info_at(ops, provider.find(needle).unwrap() as u32)
                .unwrap()
                .1;
            let SourceSymbolSignature::Method {
                clauses, result, ..
            } = &info.signature
            else {
                panic!()
            };
            assert_eq!(
                clauses[0].parameters[0].ty.kind,
                SourceTypeKind::Literal(expected.clone())
            );
            assert_eq!(result.kind, SourceTypeKind::Literal(expected.clone()));
            let at = caller.find(needle).unwrap() as u32;
            let help = index
                .call_signature_at(use_file, at + needle.len() as u32)
                .unwrap();
            assert_eq!(
                help.call.method,
                index
                    .symbol_at(ops, provider.find(needle).unwrap() as u32)
                    .unwrap()
                    .symbol
            );
            assert_eq!(help.result.kind, SourceTypeKind::Literal(expected));
            assert_eq!(
                index.call_arguments_at(use_file, at).unwrap().written[0].ordinal,
                0
            );
        }
        let info = index
            .symbol_info_at(ops, provider.find("kinds(").unwrap() as u32)
            .unwrap()
            .1;
        let SourceSymbolSignature::Method { clauses, .. } = &info.signature else {
            panic!()
        };
        assert_eq!(
            clauses[0]
                .parameters
                .iter()
                .map(|p| &p.ty.kind)
                .collect::<Vec<_>>(),
            [
                &SourceTypeKind::Literal(SourceLiteral::Char(0x61)),
                &SourceTypeKind::Literal(SourceLiteral::Long(1)),
                &SourceTypeKind::Literal(SourceLiteral::FloatBits(1.0f32.to_bits())),
                &SourceTypeKind::Literal(SourceLiteral::DoubleBits(1.0f64.to_bits())),
            ]
        );
        let help = index
            .call_signature_at(
                use_file,
                caller.find("alternatives(2)").unwrap() as u32 + 13,
            )
            .unwrap();
        assert!(
            matches!(&help.parameters[0].ty.kind, SourceTypeKind::Union { left, right }
            if left.kind == SourceTypeKind::Literal(SourceLiteral::Int(1)) && right.kind == SourceTypeKind::Literal(SourceLiteral::Int(2)))
        );
    }
}

#[test]
fn decoded_string_singleton_signatures_remain_available_without_a_runtime_string_resolver() {
    let text = "class Ops { def text(value: \"Café\\n😀\"): \"Café\\n😀\" = value }";
    let index = {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let file = named(7, text, &mut store, &mut packages);
        let method = file.classes()[0].methods().next().unwrap();
        crate::typer::SourceTyper::new(
            file.ast(),
            file.source(),
            file.index(),
            &mut store,
            defs,
            &packages,
        )
        .complete_symbol(method.symbol)
        .unwrap();
        let sources = NamedClassSources::new([&file], &store).unwrap();
        crate::ResolvedMemberIndex::build(&sources, &Default::default(), &AstArena::new(), &store)
    };
    let info = index
        .symbol_info_at(SourceId::from_index(7), text.find("text(").unwrap() as u32)
        .unwrap()
        .1;
    let SourceSymbolSignature::Method {
        clauses, result, ..
    } = &info.signature
    else {
        panic!()
    };
    let expected = SourceTypeKind::Literal(SourceLiteral::String("Café\n😀".into()));
    assert_eq!(clauses[0].parameters[0].ty.kind, expected);
    assert_eq!(result.kind, expected);
}

#[test]
fn a_literal_mismatch_keeps_the_error_and_completed_signature_but_no_failed_call() {
    let provider = "class Ops { def one(value: 1): 1 = 1 }";
    let caller = "class Use { def bad(o: Ops): 1 = o.one(2); def good(o: Ops): 1 = o.one(1) }";
    for reverse in [false, true] {
        let (index, errors) = check_values(provider, caller, reverse);
        let [diagnostic] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        let crate::SemanticIssue::Typing(report) = &diagnostic.issue else {
            panic!()
        };
        assert!(matches!(
            report.error(),
            crate::typer::TyperError::ApplicationArgumentTypeMismatch {
                argument_index: 0,
                ..
            }
        ));
        assert_eq!(
            report.code(),
            Some("typer.application_argument_type_mismatch")
        );
        let range = report.location().unwrap().span().range();
        assert_eq!(&caller[range.start() as usize..range.end() as usize], "2");
        assert!(
            index
                .symbol_info_at(
                    SourceId::from_index(7),
                    provider.find("one(").unwrap() as u32
                )
                .is_some()
        );
        assert!(
            index
                .call_at(
                    SourceId::from_index(2),
                    caller.find("one(2)").unwrap() as u32
                )
                .is_none()
        );
        assert!(
            index
                .call_at(
                    SourceId::from_index(2),
                    caller.find("one(1)").unwrap() as u32
                )
                .is_some()
        );
    }
}

#[test]
fn nested_literal_arguments_keep_named_occurrences_without_fabricated_literal_symbols() {
    let provider = "package model\nclass Item; class Box[T](val value: T)";
    let caller = "package model\nclass Use(input: Box[1]) { val field: Box[1] = input; def accept(box: Box[1], value: 1 | Item): Box[1] = { val local: Box[1] = box; local }; def generic[T](x: T): Int = 1; def invoke(): Int = generic[1](1); def make(): Box[1] = new Box[1](1); def bound[T <: Box[1]](value: T): Int = 1; def by(value: => (1 | Item), values: Box[true]*): Int = 1 }";
    for reverse in [false, true] {
        let (index, errors) = check_values(provider, caller, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let source = SourceId::from_index(2);
        let boxed = index
            .symbol_at(
                SourceId::from_index(7),
                provider.find("Box[").unwrap() as u32,
            )
            .unwrap()
            .symbol;
        let mut roles = Vec::new();
        for (byte, _) in caller.match_indices("Box[") {
            let reference = index
                .type_reference_at(source, byte as u32)
                .expect("missing Box with literal argument");
            assert_eq!(reference.symbol, boxed);
            let SourceTypeKind::Applied { arguments, .. } = &reference.ty.kind else {
                panic!()
            };
            assert!(matches!(arguments[0].kind, SourceTypeKind::Literal(_)));
            roles.push(reference.role);
        }
        assert_eq!(
            index.references_to(boxed).len(),
            caller.matches("Box[").count()
        );
        assert!(
            roles
                .iter()
                .any(|r| matches!(r, crate::TypeReferenceRole::ConstructorParameter { .. }))
        );
        assert!(
            roles
                .iter()
                .any(|r| matches!(r, crate::TypeReferenceRole::Field { .. }))
        );
        assert!(
            roles
                .iter()
                .any(|r| matches!(r, crate::TypeReferenceRole::Local { .. }))
        );
        assert!(
            roles
                .iter()
                .any(|r| matches!(r, crate::TypeReferenceRole::UpperBound { .. }))
        );
        assert!(
            roles
                .iter()
                .any(|r| matches!(r, crate::TypeReferenceRole::MethodParameter { .. }))
        );
        for (byte, _) in caller.match_indices("[1]") {
            assert!(index.symbol_at(source, byte as u32 + 1).is_none());
            assert!(index.type_reference_at(source, byte as u32 + 1).is_none());
        }
        let make_at = caller.find("new Box[1](1)").unwrap() as u32 + 4;
        let help = index
            .primary_constructor_signature_at(source, make_at + "Box[1](".len() as u32)
            .unwrap();
        assert_eq!(
            help.parameters[0].ty.kind,
            SourceTypeKind::Literal(SourceLiteral::Int(1))
        );
        let generic = caller.find("generic[1]").unwrap() as u32;
        assert_eq!(
            index
                .call_instantiation_at(source, generic)
                .unwrap()
                .type_arguments[0]
                .kind,
            SourceTypeKind::Literal(SourceLiteral::Int(1))
        );
    }
}

#[test]
fn function_tuple_and_union_components_do_not_lose_named_siblings_of_literals() {
    let text = "package model\nclass Use { def f(fun: (1 | A) => B, pair: (true, A), nested: Box[1 | B]): Int = 1 }";
    for reverse in [false, true] {
        let (index, errors) = super::function_tuple_types::check_shapes(text, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        for (byte, _) in text.match_indices('A').chain(text.match_indices('B')) {
            let reference = index
                .type_reference_at(SourceId::from_index(2), byte as u32)
                .expect("missing named sibling of a literal");
            assert_eq!(reference.target.unwrap().source, SourceId::from_index(7));
            assert!(matches!(
                reference.role,
                crate::TypeReferenceRole::MethodParameter { .. }
            ));
        }
    }
}
