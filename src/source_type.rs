//! Facade paths and integration coverage for the shared owned type views.
pub use crate::core::{SourceType, SourceTypeError, SourceTypeKind, SourceTypeParameter};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{Definitions, SemanticStore, Type, TypeRefTarget};

    #[test]
    fn literal_singleton_types_preserve_exact_payloads_after_store_release() {
        use crate::SourceLiteral;
        use crate::core::Constant;
        let values = {
            let mut store = SemanticStore::new();
            let _defs = Definitions::bootstrap(&mut store);
            let text = store.names.intern("Café\n😀\\\"");
            let values = [
                (Constant::Boolean(true), SourceLiteral::Boolean(true)),
                (Constant::Boolean(false), SourceLiteral::Boolean(false)),
                (Constant::Char(0xD800), SourceLiteral::Char(0xD800)),
                (Constant::Int(i32::MIN), SourceLiteral::Int(i32::MIN)),
                (Constant::Long(i64::MAX), SourceLiteral::Long(i64::MAX)),
                (
                    Constant::FloatBits(0x80000000),
                    SourceLiteral::FloatBits(0x80000000),
                ),
                (
                    Constant::FloatBits(0x7fc01234),
                    SourceLiteral::FloatBits(0x7fc01234),
                ),
                (
                    Constant::DoubleBits(0x8000000000000000),
                    SourceLiteral::DoubleBits(0x8000000000000000),
                ),
                (
                    Constant::DoubleBits(0x7ff8000000001234),
                    SourceLiteral::DoubleBits(0x7ff8000000001234),
                ),
                (
                    Constant::String(text),
                    SourceLiteral::String("Café\n😀\\\"".into()),
                ),
            ];
            values
                .into_iter()
                .map(|(value, expected)| {
                    let ty = store.types.alloc(Type::Constant(value));
                    let checkpoint = store.checkpoint();
                    let view = SourceType::capture(&store, ty).unwrap();
                    assert_eq!(store.checkpoint(), checkpoint);
                    (ty, view, expected)
                })
                .collect::<Vec<_>>()
        };
        for (ty, view, expected) in values {
            assert_eq!(view.ty, ty);
            assert!(view.as_named().is_none());
            assert_eq!(view.kind, SourceTypeKind::Literal(expected));
        }
        assert_ne!(SourceLiteral::Int(1), SourceLiteral::Long(1));
        assert_ne!(
            SourceLiteral::FloatBits(0),
            SourceLiteral::FloatBits(0x80000000)
        );
        assert_eq!(
            SourceLiteral::DoubleBits(0x7ff8000000001234),
            SourceLiteral::DoubleBits(0x7ff8000000001234)
        );
    }

    #[test]
    fn unsupported_literal_payloads_and_missing_strings_return_typed_errors() {
        use crate::core::Constant;
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        for value in [
            Constant::Unit,
            Constant::Null,
            Constant::Byte(1),
            Constant::Short(1),
            Constant::Class(defs.int),
            Constant::StringUtf16(vec![0xD800]),
        ] {
            let ty = store.types.alloc(Type::Constant(value));
            let checkpoint = store.checkpoint();
            assert_eq!(
                SourceType::capture(&store, ty),
                Err(SourceTypeError::Unsupported(ty))
            );
            assert_eq!(store.checkpoint(), checkpoint);
        }
        let unavailable = store.names.intern("not in the target name table");
        let mut target = SemanticStore::new();
        let missing = target
            .types
            .alloc(Type::Constant(Constant::String(unavailable)));
        assert_eq!(
            SourceType::capture(&target, missing),
            Err(SourceTypeError::Unsupported(missing))
        );
        let literal = store.types.alloc(Type::Constant(Constant::Int(1)));
        let within_budget = store.types.alloc(Type::Applied {
            tycon: defs.object_type,
            args: vec![literal; 254],
        });
        let over_budget = store.types.alloc(Type::Applied {
            tycon: defs.object_type,
            args: vec![literal; 255],
        });
        assert!(SourceType::capture(&store, within_budget).is_ok());
        assert_eq!(
            SourceType::capture(&store, over_budget),
            Err(SourceTypeError::LimitExceeded(literal))
        );
    }

    #[test]
    fn parameter_wrappers_have_owned_structural_views() {
        let (by_name, repeated, leaf, left, right) = {
            let mut store = SemanticStore::new();
            let defs = Definitions::bootstrap(&mut store);
            let leaf = store.types.alloc(Type::Or {
                left: defs.int,
                right: defs.boolean,
            });
            let by_name = store.types.alloc(Type::ByName { result: leaf });
            let repeated = store.types.alloc(Type::Repeated { element: leaf });
            let mark = store.checkpoint();
            let result = (
                by_name,
                repeated,
                leaf,
                SourceType::capture(&store, by_name).unwrap(),
                SourceType::capture(&store, repeated).unwrap(),
            );
            assert_eq!(store.checkpoint(), mark);
            result
        };
        assert_eq!((left.ty, right.ty), (by_name, repeated));
        assert!(left.as_named().is_none() && right.as_named().is_none());
        let SourceTypeKind::ByName { result } = left.kind else {
            panic!()
        };
        let SourceTypeKind::Repeated { element } = right.kind else {
            panic!()
        };
        assert_eq!((result.ty, element.ty), (leaf, leaf));
        assert_eq!(result, element);
        let SourceTypeKind::Union { left, right } = &result.kind else {
            panic!()
        };
        assert_eq!(left.as_named().unwrap().name.as_ref(), "Int");
        assert_eq!(right.as_named().unwrap().name.as_ref(), "Boolean");
    }

    #[test]
    fn parameter_wrapper_cycles_missing_children_and_shared_limits_are_typed_errors() {
        for by_name in [true, false] {
            let mut store = SemanticStore::new();
            let defs = Definitions::bootstrap(&mut store);
            let wrap = |child| {
                if by_name {
                    Type::ByName { result: child }
                } else {
                    Type::Repeated { element: child }
                }
            };
            let recursive = store.types.reserve();
            store.types.fill(recursive, wrap(recursive.id()));
            assert_eq!(
                SourceType::capture(&store, recursive.id()),
                Err(SourceTypeError::Cycle(recursive.id()))
            );
            let missing = store.types.reserve();
            let outer = store.types.alloc(wrap(missing.id()));
            assert_eq!(
                SourceType::capture(&store, outer),
                Err(SourceTypeError::Unavailable(missing.id()))
            );
            let unsupported = store.types.alloc(Type::NoPrefix);
            let outer = store.types.alloc(wrap(unsupported));
            assert_eq!(
                SourceType::capture(&store, outer),
                Err(SourceTypeError::Unsupported(unsupported))
            );
            let mut deep = defs.int;
            for _ in 0..63 {
                deep = store.types.alloc(wrap(deep));
            }
            assert!(SourceType::capture(&store, deep).is_ok());
            deep = store.types.alloc(wrap(deep));
            assert!(matches!(
                SourceType::capture(&store, deep),
                Err(SourceTypeError::LimitExceeded(_))
            ));
            let shared = store.types.alloc(wrap(defs.int));
            let good = store.types.alloc(Type::Applied {
                tycon: defs.object_type,
                args: vec![shared; 127],
            });
            let bad = store.types.alloc(Type::Applied {
                tycon: defs.object_type,
                args: vec![shared; 128],
            });
            let mark = store.checkpoint();
            assert!(SourceType::capture(&store, good).is_ok());
            assert!(matches!(
                SourceType::capture(&store, bad),
                Err(SourceTypeError::LimitExceeded(_))
            ));
            assert_eq!(store.checkpoint(), mark);
        }
    }

    #[test]
    fn class_owned_type_parameters_keep_their_canonical_symbol() {
        use crate::core::{Packages, SourceId, SymbolInfo};
        let (symbol, view) = {
            let mut store = SemanticStore::new();
            let defs = Definitions::bootstrap(&mut store);
            let mut packages = Packages::new();
            let source = SourceId::from_index(7);
            let file = crate::parse_source(
                source,
                "class Box[T] { def keep(x: T): T = x }",
                Default::default(),
            )
            .unwrap()
            .bind(&mut store.names)
            .name("Box.scala", &mut store, &mut packages)
            .unwrap()
            .into_classes(&store)
            .unwrap();
            let class = &file.classes()[0];
            let method = class.methods().next().unwrap().symbol;
            let mut typer = crate::typer::SourceTyper::new(
                file.ast(),
                source,
                file.index(),
                &mut store,
                defs,
                &packages,
            );
            for symbol in [class.constructor, class.symbol, method] {
                typer.complete_symbol(symbol).unwrap();
            }
            drop(typer);
            let SymbolInfo::Complete(ty) = store.symbols.info(method) else {
                panic!()
            };
            let Type::Method(method) = store.types.get(*ty) else {
                panic!()
            };
            let Type::TypeRef {
                target: TypeRefTarget::Symbol(symbol),
                ..
            } = store.types.get(method.result)
            else {
                panic!()
            };
            let symbol = *symbol;
            let result = method.result;
            let wrong_prefix = store.types.alloc(Type::ThisType {
                class: class.constructor,
            });
            let wrong = store.types.alloc(Type::TypeRef {
                prefix: wrong_prefix,
                target: TypeRefTarget::Symbol(symbol),
            });
            assert_eq!(
                SourceType::capture(&store, wrong),
                Err(SourceTypeError::Unsupported(wrong))
            );
            (symbol, SourceType::capture(&store, result).unwrap())
        };
        assert!(
            matches!(view.kind, SourceTypeKind::TypeParameter { symbol: id, ref name } if id == symbol && &**name == "T")
        );
    }

    #[test]
    fn same_named_method_parameters_keep_distinct_binders_after_analysis() {
        let captured = {
            use crate::core::{Packages, SourceId, SymbolInfo};
            let mut store = SemanticStore::new();
            let defs = Definitions::bootstrap(&mut store);
            let mut packages = Packages::new();
            let source = SourceId::from_index(7);
            let text = "class C { def keep[T](x: T): T = x; def other[T](x: T): T = x }";
            let file = crate::parse_source(source, text, Default::default())
                .unwrap()
                .bind(&mut store.names)
                .name("C.scala", &mut store, &mut packages)
                .unwrap()
                .into_classes(&store)
                .unwrap();
            let class = &file.classes()[0];
            let mut typer = crate::typer::SourceTyper::new(
                file.ast(),
                source,
                file.index(),
                &mut store,
                defs,
                &packages,
            );
            for symbol in [class.constructor, class.symbol]
                .into_iter()
                .chain(class.methods().map(|m| m.symbol))
            {
                typer.complete_symbol(symbol).unwrap();
            }
            drop(typer);
            class
                .methods()
                .map(|method| {
                    let SymbolInfo::Complete(binder) = store.symbols.info(method.symbol) else {
                        panic!()
                    };
                    let Type::Poly(poly) = store.types.get(*binder) else {
                        panic!()
                    };
                    let Type::Method(inner) = store.types.get(poly.result) else {
                        panic!()
                    };
                    let params = SourceTypeParameter::capture_all(&store, *binder).unwrap();
                    assert_eq!(
                        (params[0].low.ty, params[0].high.ty),
                        (defs.nothing_type, defs.any_type)
                    );
                    let argument = SourceType::capture(&store, inner.params[0].ty).unwrap();
                    let result = SourceType::capture(&store, inner.result).unwrap();
                    (*binder, params, argument, result)
                })
                .collect::<Vec<_>>()
        };
        assert_ne!(captured[0].0, captured[1].0);
        for (binder, params, argument, result) in captured {
            assert_eq!(
                (params[0].binder, params[0].index, &*params[0].name),
                (binder, 0, "T")
            );
            for view in [argument, result] {
                assert!(
                    matches!(view.kind, SourceTypeKind::Parameter { binder: id, index: 0, ref name }
                    if id == binder && &**name == "T")
                );
            }
        }
    }

    #[test]
    fn recursive_bounds_keep_parameter_edges_and_reject_invalid_ordinals() {
        use crate::core::{PolyType, TypeName, TypeParam};
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let binder = store.types.reserve();
        let parameter = store.types.alloc(Type::ParamRef {
            binder: binder.id(),
            index: 0,
        });
        let high = store.types.alloc(Type::Applied {
            tycon: defs.object_type,
            args: vec![parameter],
        });
        let bounds = store.types.alloc(Type::Bounds {
            low: defs.nothing_type,
            high,
        });
        let name = TypeName::new(store.names.intern("T"));
        store.types.fill(
            binder,
            Type::Poly(PolyType {
                params: vec![TypeParam {
                    name,
                    bounds,
                    declared_variance: None,
                }],
                result: defs.int,
            }),
        );
        let captured = SourceTypeParameter::capture_all(&store, binder.id()).unwrap();
        let SourceTypeKind::Applied { arguments, .. } = &captured[0].high.kind else {
            panic!()
        };
        assert!(
            matches!(arguments[0].kind, SourceTypeKind::Parameter { binder: id, index: 0, .. } if id == binder.id())
        );
        let invalid = store.types.alloc(Type::ParamRef {
            binder: binder.id(),
            index: 1,
        });
        assert_eq!(
            SourceType::capture(&store, invalid),
            Err(SourceTypeError::InvalidParameter {
                binder: binder.id(),
                index: 1
            })
        );
        let invalid = store.types.alloc(Type::ParamRef {
            binder: defs.int,
            index: 0,
        });
        assert_eq!(
            SourceType::capture(&store, invalid),
            Err(SourceTypeError::InvalidParameter {
                binder: defs.int,
                index: 0
            })
        );
    }

    #[test]
    fn unions_and_intersections_preserve_shape_without_normalizing() {
        let (intersection, union, int, boolean, view) = {
            let mut store = SemanticStore::new();
            let defs = Definitions::bootstrap(&mut store);
            let union = store.types.alloc(Type::Or {
                left: defs.int,
                right: defs.boolean,
            });
            let intersection = store.types.alloc(Type::And {
                left: union,
                right: defs.int,
            });
            (
                intersection,
                union,
                defs.int,
                defs.boolean,
                SourceType::capture(&store, intersection).unwrap(),
            )
        };
        assert_eq!(view.ty, intersection);
        let SourceTypeKind::Intersection { left, right } = view.kind else {
            panic!()
        };
        assert_eq!((left.ty, right.ty), (union, int));
        let SourceTypeKind::Union { left, right } = left.kind else {
            panic!()
        };
        assert_eq!((left.ty, right.ty), (int, boolean));
        assert_eq!(&*left.as_named().unwrap().name, "Int");
    }

    #[test]
    fn applications_preserve_nested_arguments_and_canonical_identity() {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let inner = store.types.alloc(Type::Applied {
            tycon: defs.int,
            args: vec![defs.boolean],
        });
        let outer = store.types.alloc(Type::Applied {
            tycon: defs.any_type,
            args: vec![inner, defs.int],
        });
        let before = store.checkpoint();
        let view = SourceType::capture(&store, outer).unwrap();
        assert_eq!(store.checkpoint(), before);
        assert!(view.as_named().is_none());
        let SourceTypeKind::Applied {
            constructor,
            arguments,
        } = view.kind
        else {
            panic!()
        };
        assert_eq!(constructor.ty, defs.any_type);
        assert_eq!(
            arguments.iter().map(|arg| arg.ty).collect::<Vec<_>>(),
            [inner, defs.int]
        );
        let SourceTypeKind::Applied { arguments, .. } = &arguments[0].kind else {
            panic!()
        };
        assert_eq!(arguments[0].ty, defs.boolean);
    }

    #[test]
    fn structural_cycles_and_expansion_limits_return_no_partial_view() {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let recursive = store.types.reserve();
        store.types.fill(
            recursive,
            Type::Applied {
                tycon: recursive.id(),
                args: vec![],
            },
        );
        assert_eq!(
            SourceType::capture(&store, recursive.id()),
            Err(SourceTypeError::Cycle(recursive.id()))
        );
        let mut deep = defs.int;
        for _ in 0..65 {
            deep = store.types.alloc(Type::Applied {
                tycon: deep,
                args: vec![],
            });
        }
        assert!(matches!(
            SourceType::capture(&store, deep),
            Err(SourceTypeError::LimitExceeded(_))
        ));
        let wide = store.types.alloc(Type::Applied {
            tycon: defs.any_type,
            args: vec![defs.int; 256],
        });
        assert!(matches!(
            SourceType::capture(&store, wide),
            Err(SourceTypeError::LimitExceeded(_))
        ));
        let bad_child = store.types.alloc(Type::NoPrefix);
        let unsupported = store.types.alloc(Type::Applied {
            tycon: defs.any_type,
            args: vec![bad_child],
        });
        assert_eq!(
            SourceType::capture(&store, unsupported),
            Err(SourceTypeError::Unsupported(bad_child))
        );
    }

    #[test]
    fn named_types_keep_their_ids_and_names_after_the_session_is_released() {
        let (ty, symbol, view) = {
            let mut store = SemanticStore::new();
            let defs = Definitions::bootstrap(&mut store);
            let before = store.checkpoint();
            let view = SourceType::capture(&store, defs.int).unwrap();
            assert_eq!(store.checkpoint(), before);
            (defs.int, view.as_named().unwrap().symbol, view)
        };
        assert_eq!(view.ty, ty);
        let named = view.as_named().unwrap();
        assert_eq!((named.ty, named.symbol, &*named.name), (ty, symbol, "Int"));
    }

    #[test]
    fn unavailable_and_unsupported_types_have_distinct_typed_errors() {
        let mut store = SemanticStore::new();
        let unfilled = store.types.reserve();
        assert_eq!(
            SourceType::capture(&store, unfilled.id()),
            Err(SourceTypeError::Unavailable(unfilled.id()))
        );
        let unsupported = store.types.alloc(Type::NoPrefix);
        assert_eq!(
            SourceType::capture(&store, unsupported),
            Err(SourceTypeError::Unsupported(unsupported))
        );
    }
}
