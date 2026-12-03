use super::value_annotations::check_values;
use super::*;

#[test]
fn compound_annotations_preserve_each_leaf_role_and_owned_nested_shape() {
    let model = "package model\nclass Left; class Right; class Box[T]";
    let text = "package model\nclass Use(seed: (Left | Right)) { val field: ((Left | Right)) = seed; def union(x: (Left | Right)): (Left | Right) = x; def meet(x: Left & Right): Int = 1; def nested(x: Box[(Left | Right) & (Left | Right)]): Int = 7 }";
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
