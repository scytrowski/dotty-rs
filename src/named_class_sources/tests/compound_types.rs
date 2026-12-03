use super::value_annotations::check_values;
use super::*;

#[test]
fn compound_annotations_preserve_each_leaf_role_and_owned_nested_shape() {
    let model = "package model\nclass Left; class Right; class Box[T]";
    let text = "package model\nclass Use(seed: (Left | Right)) { val field: ((Left | Right)) = seed; def union(x: (Left | Right)): (Left | Right) = x; def meet(x: Left & Right): Int = 1; def nested(x: Box[(Left | Right) & (Left | Right)]): Int = 7; def wrapped(x: (Box)[Left | Right]): Int = 1 }";
    for reverse in [false, true] {
        let (index, errors) = check_values(model, text, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let source = SourceId::from_index(2);
        let provider = SourceId::from_index(7);
        for name in ["Left", "Right"] {
            let class = index
                .symbol_at(provider, model.find(name).unwrap() as u32)
                .unwrap();
            let mut expected = Vec::new();
            for (at, _) in text.match_indices(name) {
                let reference = index
                    .type_reference_at(source, at as u32)
                    .expect("missing compound leaf");
                assert_eq!(reference.symbol, class.symbol);
                assert_eq!(reference.target.unwrap().source, provider);
                assert_eq!(
                    reference.origin.span().range(),
                    crate::core::TextRange::new(at as u32, at as u32 + name.len() as u32).unwrap()
                );
                assert_eq!(reference.ty.as_named().unwrap().symbol, class.symbol);
                assert_eq!(
                    index.symbol_at(source, at as u32).unwrap().symbol,
                    class.symbol
                );
                expected.push(at as u32);
            }
            assert_eq!(
                index
                    .references_to(class.symbol)
                    .iter()
                    .filter(|s| s.source() == source)
                    .map(|s| s.span().range().start())
                    .collect::<Vec<_>>(),
                expected
            );
        }
        for (at, ch) in text
            .char_indices()
            .filter(|(_, c)| matches!(c, '|' | '&' | '(' | ')'))
        {
            assert!(
                index.type_reference_at(source, at as u32).is_none(),
                "{ch} at {at}"
            );
        }
        let at = text.find("Box[").unwrap() as u32;
        let reference = index.type_reference_at(source, at).unwrap();
        let crate::SourceTypeKind::Applied { arguments, .. } = &reference.ty.kind else {
            panic!()
        };
        let crate::SourceTypeKind::Intersection { left, right } = &arguments[0].kind else {
            panic!()
        };
        assert!(matches!(left.kind, crate::SourceTypeKind::Union { .. }));
        assert!(matches!(right.kind, crate::SourceTypeKind::Union { .. }));
        let wrapped = text.find("(Box)").unwrap() as u32 + 1;
        let reference = index.type_reference_at(source, wrapped).unwrap();
        let crate::SourceTypeKind::Applied { arguments, .. } = &reference.ty.kind else {
            panic!()
        };
        assert!(matches!(
            arguments[0].kind,
            crate::SourceTypeKind::Union { .. }
        ));
        let first = index
            .type_reference_at(source, text.find("Left").unwrap() as u32)
            .unwrap();
        assert!(matches!(
            first.role,
            crate::TypeReferenceRole::ConstructorParameter { .. }
        ));
        let field = text.find("field:").unwrap();
        let at = field + text[field..].find("Left").unwrap();
        assert!(matches!(
            index.type_reference_at(source, at as u32).unwrap().role,
            crate::TypeReferenceRole::Field { .. }
        ));
        let meet = text.find("meet(").unwrap();
        let at = meet + text[meet..].find("Left").unwrap();
        assert_eq!(
            index.method_type_at(source, at as u32).unwrap().class,
            first.symbol
        );
        assert_eq!(
            index
                .constructor_type_at(source, text.find("Left").unwrap() as u32)
                .unwrap()
                .class,
            first.symbol
        );
    }
}

#[test]
fn compound_unions_cover_bounds_locals_explicit_calls_and_constructor_arguments() {
    let model = "package model\nclass A; class B; class Box[T]";
    let text = "package model\nclass Use { def id[T](x: T): T = x; def upper[T >: model.A <: (model.A | model.B)](x: T): Int = 1; def shadow[A](x: (A | model.A)): Int = 1; def run(x: (model.A | model.B)): Int = { val local: (model.A | model.B) = x; id[(model.A | model.B)](local); new Box[(model.A | model.B)](); 7 } }";
    for reverse in [false, true] {
        let (index, errors) = check_values(model, text, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let source = SourceId::from_index(2);
        for (needle, expected_role) in [
            ("T >: model.A", "lower"),
            ("<: (model.A | model.B)", "upper"),
            ("local: (model.A | model.B)", "local"),
            ("id[(model.A | model.B)]", "method"),
            ("new Box[(model.A | model.B)]", "constructor"),
        ] {
            let start = text.find(needle).unwrap();
            let at = start + needle.find("model.A").unwrap() + 6;
            let reference = index.type_reference_at(source, at as u32).unwrap();
            assert_eq!(reference.target.unwrap().source, SourceId::from_index(7));
            assert!(match reference.role {
                crate::TypeReferenceRole::LowerBound { .. } => expected_role == "lower",
                crate::TypeReferenceRole::UpperBound { .. } => expected_role == "upper",
                crate::TypeReferenceRole::Local { .. } => expected_role == "local",
                crate::TypeReferenceRole::MethodTypeArgument { ordinal: 0, .. } =>
                    expected_role == "method",
                crate::TypeReferenceRole::ConstructorTypeArgument { ordinal: 0, .. } =>
                    expected_role == "constructor",
                _ => false,
            });
        }
        let shadow = index
            .type_parameter_at(source, text.find("shadow[A]").unwrap() as u32 + 7)
            .unwrap();
        let unqualified = text.find("(A | model.A)").unwrap() as u32 + 1;
        let left = index.type_reference_at(source, unqualified).unwrap();
        let right = index.type_reference_at(source, unqualified + 10).unwrap();
        assert_eq!(left.symbol, shadow.symbol);
        assert_eq!(left.owner, Some(shadow.owner));
        assert_ne!(left.symbol, right.symbol);
        assert!(matches!(
            left.ty.kind,
            crate::SourceTypeKind::Parameter { .. }
        ));
    }
}

#[test]
fn unsupported_intersection_checks_keep_signature_occurrences_without_failed_body_evidence() {
    let model = "package model\nclass A; class B; class Box[T]";
    let text = "package model\nclass Use(input: (model.A & model.B)) { val field: (model.A & model.B) = input; def bad(x: (model.A & model.B)): (model.A & model.B) = { val local: Int = 1; x }; def ignore[T](): Int = 1; def badCall(): Int = ignore[(model.A & model.B)](); def badNew(): Int = { new Box[(model.A & model.B)](); 7 }; def good(x: (model.A | model.B)): Int = 7 }";
    for reverse in [false, true] {
        let (index, errors) = check_values(model, text, reverse);
        assert_eq!(errors.len(), 4, "{errors:?}");
        let mut observed = Vec::new();
        for error in &errors {
            let crate::SemanticIssue::Typing(report) = &error.issue else {
                panic!()
            };
            observed.push((
                report.error(),
                report.location().map(|s| {
                    let r = s.span().range();
                    &text[r.start() as usize..r.end() as usize]
                }),
            ));
        }
        assert_eq!(
            observed.iter().map(|(_, site)| *site).collect::<Vec<_>>(),
            [
                Some("input"),
                Some("{ val local: Int = 1; x }"),
                Some("(model.A & model.B)"),
                Some("(model.A & model.B)")
            ]
        );
        for (ordinal, diagnostic) in errors.iter().enumerate() {
            let crate::SemanticIssue::Typing(report) = &diagnostic.issue else {
                panic!()
            };
            assert_eq!(report.source(), Some(SourceId::from_index(2)));
            let cause = match (ordinal, report.error()) {
                (
                    0 | 1,
                    crate::typer::TyperError::ExpectedExpressionConformanceUnsupported {
                        error,
                        ..
                    },
                ) => error,
                (
                    2,
                    crate::typer::TyperError::ExplicitTypeArgumentBoundCheckUnsupported {
                        parameter_index: 0,
                        error,
                        ..
                    },
                ) => error,
                (
                    3,
                    crate::typer::TyperError::ConstructorTypeArgumentBoundCheckUnsupported {
                        parameter_index: 0,
                        error,
                        ..
                    },
                ) => error,
                _ => panic!("{:?}", report.error()),
            };
            assert!(matches!(
                **cause,
                crate::typer::TypeRelationError::UnsupportedType { .. }
            ));
            if ordinal >= 2 {
                assert_eq!(
                    report.code(),
                    Some(if ordinal == 2 {
                        "typer.explicit_type_argument_bound_check_unsupported"
                    } else {
                        "typer.constructor_type_argument_bound_check_unsupported"
                    })
                );
                assert_eq!(
                    report.render().message,
                    "Cannot check this type argument against its bound"
                );
            }
        }
        let source = SourceId::from_index(2);
        assert!(
            index
                .type_reference_at(source, text.find("field: (model.A").unwrap() as u32 + 14)
                .is_some()
        );
        assert!(
            index
                .type_reference_at(source, text.find("local: Int").unwrap() as u32 + 7)
                .is_none()
        );
        for needle in [
            "ignore[(model.A & model.B)]",
            "new Box[(model.A & model.B)]",
        ] {
            let start = text.find(needle).unwrap();
            let at = start + needle.find("model.A").unwrap() + 6;
            assert!(index.type_reference_at(source, at as u32).is_none());
        }
        assert!(
            index
                .type_reference_at(source, text.rfind("model.B").unwrap() as u32 + 6)
                .is_some()
        );
    }
}
