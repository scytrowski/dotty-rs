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

#[test]
fn checked_by_name_calls_keep_formal_bindings_and_all_signature_clauses() {
    let provider = "class Ops { def take(a: Int, b: => Int, c: Boolean, d: => Int): Int = b; def curried(a: => Int)(b: Int): Int = b }";
    let caller = "class Use { def run(o: Ops): Int = o.take(1, 2, true, 4); def more(o: Ops): Int = o.curried(1)(2) }";
    for reverse in [false, true] {
        let (index, errors) = check_values(provider, caller, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let source = SourceId::from_index(2);
        let at = caller.find("true, 4").unwrap() as u32 + 6;
        let help = index
            .call_signature_at(source, at)
            .expect("missing checked by-name call");
        assert_eq!(help.active_parameter, Some(3));
        assert!(matches!(
            help.parameters[3].ty.kind,
            crate::SourceTypeKind::ByName { .. }
        ));
        let arguments = index.call_clause_arguments_at(source, at).unwrap();
        assert_eq!(
            arguments
                .written
                .iter()
                .map(|w| w.ordinal)
                .collect::<Vec<_>>(),
            [0, 1, 2, 3]
        );
        let label = index
            .parameter_at(
                SourceId::from_index(7),
                provider.find("d: =>").unwrap() as u32,
            )
            .unwrap();
        assert_eq!((label.method, label.ordinal), (help.call.method, 3));
        let more = caller.find("curried(1)(2)").unwrap();
        let help = index.call_signature_at(source, more as u32 + 11).unwrap();
        assert_eq!((help.active_clause, help.active_parameter), (1, Some(0)));
        assert_eq!(help.clauses.len(), 2);
        assert!(matches!(
            help.clauses[0].parameters[0].ty.kind,
            crate::SourceTypeKind::ByName { .. }
        ));
    }
}

#[test]
fn unfinished_by_name_calls_compare_values_to_result_types_without_guessing_unsupported_calls() {
    let provider = "class Box[T] { def take(a: T, b: => Int, c: Boolean, d: => Int): Int = b; def generic[U](x: => U): Int = 1; def pick(x: Int): Int = x; def pick(x: => Boolean): Int = 1; def many(values: Int*): Int = 1; def choose[U](x: U): Int = 1; def choose[U](x: => Box[U]): Int = 1; def visible(x: Int): Int = x; private def visible(x: => Boolean): Int = 1 }";
    for reverse in [false, true] {
        for (expression, supported) in [
            ("b.take(1, 2, true,", true),
            ("b.take(1, false,", false),
            ("b.generic[Int](", false),
            ("b.pick(", false),
            ("b.many(", false),
            ("b.choose[Int](", false),
            ("b.visible(", true),
        ] {
            let (index, text) =
                super::unfinished_receivers::probe(provider, expression, "Box[Int]", reverse);
            let start = text.find(expression).unwrap();
            let help = index.at(SourceId::from_index(2), (start + expression.len()) as u32);
            assert_eq!(help.is_some(), supported, "{expression}");
            if let Some(help) = help.filter(|_| expression.starts_with("b.take")) {
                let [candidate] = help.candidates.as_slice() else {
                    panic!()
                };
                assert_eq!(candidate.active_parameter, Some(3));
                assert!(
                    matches!(&candidate.parameters[3].ty.kind, crate::SourceTypeKind::ByName { result } if result.as_named().unwrap().name.as_ref() == "Int")
                );
            }
        }
    }
}

#[test]
fn unsupported_parameter_modes_keep_original_errors_and_exact_source_sites() {
    let text = "class Ops { def many(values: Int*): Int = 1; def badRead(values: Int*): Int = values; def generic[T](value: => T): Int = 1; def badCall(): Int = many(1); def badGeneric(): Int = generic(1); def good(): Int = 7 }";
    for reverse in [false, true] {
        let (index, errors) = check_values(MODEL, text, reverse);
        assert_eq!(errors.len(), 3, "{errors:?}");
        let observed: Vec<_> = errors
            .iter()
            .map(|d| {
                let crate::SemanticIssue::Typing(report) = &d.issue else {
                    panic!()
                };
                (
                    report.error(),
                    report.location().map(|s| {
                        let r = s.span().range();
                        &text[r.start() as usize..r.end() as usize]
                    }),
                )
            })
            .collect();
        for (ordinal, diagnostic) in errors.iter().enumerate() {
            let crate::SemanticIssue::Typing(report) = &diagnostic.issue else {
                panic!()
            };
            assert!(match (ordinal, report.error()) {
                (0, crate::typer::TyperError::VarargsParameterReferenceDeferred { source, .. })
                | (
                    1,
                    crate::typer::TyperError::VarargsApplicationParameterDeferred {
                        source,
                        parameter_index: 0,
                        ..
                    },
                )
                | (
                    2,
                    crate::typer::TyperError::UnsupportedPolymorphicApplicationShape {
                        source, ..
                    },
                ) => *source == SourceId::from_index(2),
                _ => false,
            });
            let (code, message) = [
                (
                    "typer.varargs_parameter_reference_deferred",
                    "Reading a repeated parameter requires sequence typing",
                ),
                (
                    "typer.varargs_application_parameter_deferred",
                    "Calls with repeated parameters are not supported yet",
                ),
                (
                    "typer.unsupported_polymorphic_application_shape",
                    "This polymorphic application shape is not supported yet",
                ),
            ][ordinal];
            assert_eq!(report.code(), Some(code));
            assert_eq!(report.render().message, message);
        }
        assert_eq!(
            observed.iter().map(|(_, site)| *site).collect::<Vec<_>>(),
            [Some("values"), Some("many(1)"), Some("generic(1)")]
        );
        assert!(
            index
                .symbol_info_at(SourceId::from_index(2), text.find("good(").unwrap() as u32)
                .is_some()
        );
    }
}
