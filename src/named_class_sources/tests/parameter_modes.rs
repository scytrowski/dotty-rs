use super::value_annotations::check_values;
use super::*;

const MODEL: &str = "package model\nclass Item; class Box[T]";

#[test]
fn completed_parameter_modes_keep_method_elements_and_parameter_wrappers_distinct() {
    let text = "package model\nclass Ops { def force(value: => model.Item): model.Item = value; def many(values: model.Item*): Int = 1; def generic[T](value: => Box[T]): Int = 1; def collect[T](values: T*): Int = 1; def multi(prefix: Int)(value: => model.Item, values: Box[model.Item]*): Int = 1 }";
    for reverse in [false, true] {
        let (index, errors) = check_values(MODEL, text, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let source = SourceId::from_index(2);
        for (name, repeated, clause, ordinal, token) in [
            ("force", false, 0, 0, "value: => model.Item"),
            ("many", true, 0, 0, "values: model.Item*"),
            ("generic", false, 0, 0, "value: => Box[T]"),
            ("collect", true, 0, 0, "values: T*"),
            ("multi", false, 1, 0, "value: => model.Item, values:"),
            ("multi", true, 1, 1, "values: Box[model.Item]*"),
        ] {
            let (site, info) = index
                .symbol_info_at(
                    source,
                    text.find(&format!("{name}("))
                        .or_else(|| text.find(&format!("{name}[")))
                        .unwrap() as u32,
                )
                .unwrap();
            let crate::SourceSymbolSignature::Method { clauses, .. } = &info.signature else {
                panic!()
            };
            let formal = &clauses[clause].parameters[ordinal];
            assert_eq!(formal.varargs, repeated);
            let at = text.find(token).unwrap() as u32;
            let parameter = index.parameter_at(source, at).unwrap();
            assert_eq!(
                (parameter.method, parameter.clause, parameter.ordinal),
                (site.symbol, clause, ordinal)
            );
            let (value_site, value) = index.symbol_info_at(source, at).unwrap();
            assert_eq!(value_site.symbol, parameter.parameter);
            let crate::SourceSymbolSignature::Value(ty) = &value.signature else {
                panic!()
            };
            if repeated {
                assert!(matches!(ty.kind, crate::SourceTypeKind::Repeated { .. }));
                assert!(!matches!(
                    formal.ty.kind,
                    crate::SourceTypeKind::Repeated { .. }
                ));
            } else {
                assert!(matches!(ty.kind, crate::SourceTypeKind::ByName { .. }));
                assert!(matches!(
                    formal.ty.kind,
                    crate::SourceTypeKind::ByName { .. }
                ));
            }
        }
        let generic = index
            .symbol_info_at(source, text.find("collect[").unwrap() as u32)
            .unwrap()
            .1;
        let crate::SourceSymbolSignature::Method {
            ty,
            clauses,
            type_parameters,
            ..
        } = &generic.signature
        else {
            panic!()
        };
        assert_eq!(type_parameters[0].binder, *ty);
        assert!(
            matches!(clauses[0].parameters[0].ty.kind, crate::SourceTypeKind::Parameter { binder, index: 0, .. } if binder == *ty)
        );
    }
}

#[test]
fn deferred_repeated_parameter_reads_leave_owned_declarations_available() {
    let text = "package model\nclass Ops { def bad(values: model.Item*): Int = values; def good(value: => model.Item): model.Item = value }";
    for reverse in [false, true] {
        let (index, errors) = check_values(MODEL, text, reverse);
        let [diagnostic] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        let crate::SemanticIssue::Typing(report) = &diagnostic.issue else {
            panic!()
        };
        let source = SourceId::from_index(2);
        let parameter = index
            .parameter_at(source, text.find("values:").unwrap() as u32)
            .unwrap();
        assert!(
            matches!(report.error(), crate::typer::TyperError::VarargsParameterReferenceDeferred { source: site, symbol, .. } if *site == source && *symbol == parameter.parameter)
        );
        assert!(
            index
                .symbol_info_at(source, text.find("bad(").unwrap() as u32)
                .is_some()
        );
        let value = index
            .symbol_info_at(source, text.find("values:").unwrap() as u32)
            .unwrap()
            .1;
        assert!(
            matches!(&value.signature, crate::SourceSymbolSignature::Value(ty) if matches!(ty.kind, crate::SourceTypeKind::Repeated { .. }))
        );
        assert!(
            index
                .symbol_at(source, text.find("= values").unwrap() as u32 + 2)
                .is_none()
        );
        assert!(
            index
                .symbol_info_at(source, text.find("good(").unwrap() as u32)
                .is_some()
        );
    }
}

#[test]
fn retained_repeated_signatures_do_not_advertise_unfinished_repeated_calls() {
    for reverse in [false, true] {
        let (index, text) = super::unfinished_receivers::probe(
            "class Box[T] { def many(values: T*): Int = 1 }",
            "b.many(",
            "Box[Int]",
            reverse,
        );
        let cursor = text.find("b.many(").unwrap() as u32 + 7;
        assert!(index.at(SourceId::from_index(2), cursor).is_none());
    }
}

#[test]
fn written_parameter_modes_project_canonical_leaf_types_in_the_method_binder() {
    let model = "package model\nclass Item; class Other; class Box[T]";
    let text = "package model\nclass Ops { def force(value: => model.Item): model.Item = value; def many(values: Box[model.Item]*): Int = 1; def union(value: => (model.Item | model.Other)): Int = 1; def refs[T](value: => Box[T], values: Box[T]*): Int = 1 }";
    for reverse in [false, true] {
        let (index, errors) = check_values(model, text, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let source = SourceId::from_index(2);
        for name in ["Item", "Other"] {
            let canonical = index
                .symbol_at(
                    SourceId::from_index(7),
                    model.find(&format!("class {name}")).unwrap() as u32 + 6,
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
                assert_eq!(r.symbol, canonical);
                assert_eq!(r.ty.as_named().unwrap().symbol, canonical);
                assert_eq!(r.target.unwrap().source, SourceId::from_index(7));
                assert_eq!(index.method_type_at(source, at).unwrap().class, canonical);
            }
            assert_eq!(
                index
                    .references_to(canonical)
                    .iter()
                    .filter(|s| s.source() == source)
                    .map(|s| s.span().range().start())
                    .collect::<Vec<_>>(),
                expected
            );
        }
        let method_at = text.find("refs[").unwrap() as u32;
        let method = index.symbol_info_at(source, method_at).unwrap();
        let crate::SourceSymbolSignature::Method { ty, .. } = &method.1.signature else {
            panic!()
        };
        let parameter = index.type_parameter_at(source, method_at + 5).unwrap();
        let start = text.find("refs[").unwrap();
        for (byte, _) in text[start..].match_indices("Box[T]") {
            let at = (start + byte + 4) as u32;
            let r = index.type_reference_at(source, at).unwrap();
            assert_eq!(r.symbol, parameter.symbol);
            assert!(
                matches!(r.ty.kind, crate::SourceTypeKind::Parameter { binder, index: 0, .. } if binder == *ty)
            );
            assert!(
                matches!(r.role, crate::TypeReferenceRole::MethodParameter { method: owner, .. } if owner == method.0.symbol)
            );
        }
        for (at, ch) in text
            .char_indices()
            .filter(|(_, c)| matches!(c, '*' | '=' | '>' | '|'))
        {
            assert!(
                index.type_reference_at(source, at as u32).is_none(),
                "{ch} at {at}"
            );
        }
    }
}
