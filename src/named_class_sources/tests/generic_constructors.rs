use super::*;
use crate::ClassBodyError;
use crate::core::TreeKind;

#[test]
fn explicit_generic_allocations_type_across_files_in_both_orders() {
    for reverse in [false, true] {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let box_file = named(7, "class Box[T](val value: T)", &mut store, &mut packages);
        let text = "class Use { def number(): Box[Int] = new Box[Int](7); def flag(): Box[Boolean] = new Box[Boolean](true); def read(): Int = new Box[Int](7).value; def bad(): Box[Int] = new Box[Int](false) }";
        let use_file = named(2, text, &mut store, &mut packages);
        let files = if reverse {
            [&use_file, &box_file]
        } else {
            [&box_file, &use_file]
        };
        let sources = NamedClassSources::new(files, &store).unwrap();
        let mut arena = prepare_generic_sources(&sources, &mut store, defs, &packages);
        let (_, report) = sources
            .check_class_body(
                use_file.classes()[0].symbol,
                &mut store,
                defs,
                &packages,
                &mut arena,
                NoResolver,
            )
            .into_parts();
        let [ClassBodyError::Member { error, .. }] = report.errors.as_slice() else {
            panic!("{report:?}")
        };
        assert!(
            matches!(error, TyperError::ApplicationArgumentTypeMismatch { argument_index:0, expected, .. } if *expected == defs.int),
            "{error:?}"
        );
        let span = crate::typer_error_span(error, use_file.ast()).unwrap();
        assert_eq!(span.source(), use_file.source());
        let range = span.span().range();
        assert_eq!(&text[range.start() as usize..range.end() as usize], "false");
    }
}

#[test]
fn foreign_generic_constructor_keeps_bound_and_arity_errors_typed() {
    for reverse in [false, true] {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let provider = named(
            7,
            "class Limited[T <: Int](val value: T)",
            &mut store,
            &mut packages,
        );
        let text = "class Use { def bound(): Any = new Limited[Boolean](false); def arity(): Any = new Limited[Int, Boolean](7) }";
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
        let mut arena = prepare_generic_sources(&sources, &mut store, defs, &packages);
        let (_, report) = sources
            .check_class_body(
                caller.classes()[0].symbol,
                &mut store,
                defs,
                &packages,
                &mut arena,
                NoResolver,
            )
            .into_parts();
        let [
            ClassBodyError::Member { error: bound, .. },
            ClassBodyError::Member { error: arity, .. },
        ] = report.errors.as_slice()
        else {
            panic!("{report:?}")
        };
        assert!(
            matches!(bound, TyperError::ConstructorTypeArgumentBoundViolation { constructor, parameter_index:0, argument, bound, .. } if *constructor == provider.classes()[0].constructor && *argument==defs.boolean && *bound==defs.int),
            "{bound:?}"
        );
        let span = crate::typer_error_span(bound, caller.ast()).unwrap();
        let range = span.span().range();
        assert_eq!(
            &text[range.start() as usize..range.end() as usize],
            "Boolean"
        );
        assert!(crate::typer_error_span_with(bound, |_| None).is_none());
        assert!(
            matches!(arity, TyperError::ConstructorTypeArgumentArityMismatch { constructor, expected:1, actual:2, source, .. } if *constructor == provider.classes()[0].constructor && *source == caller.source()),
            "{arity:?}"
        );
        let span = crate::typer_error_span(arity, caller.ast()).unwrap();
        let range = span.span().range();
        assert_eq!(
            &text[range.start() as usize..range.end() as usize],
            "Limited[Int, Boolean]"
        );
    }
}

fn prepare_generic_sources(
    sources: &NamedClassSources<'_>,
    store: &mut SemanticStore,
    defs: Definitions,
    packages: &Packages,
) -> AstArena<Typed> {
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut phase =
        crate::ClassHeaderPhase::prepare(sources, store, defs, packages, &mut arena, &mut bindings);
    phase.complete_all();
    let report = phase.finish();
    assert!(
        report.failures.is_empty() && report.blockages.is_empty(),
        "{report:?}"
    );
    let selection = sources.member_signatures(report.ready, store).unwrap();
    let mut phase = crate::MemberSignaturePhase::new(&selection, store, defs, packages);
    phase.complete_all(NoResolver);
    let report = phase.finish();
    assert!(
        report.failures.is_empty() && report.blockages.is_empty(),
        "{report:?}"
    );
    arena
}

#[test]
fn inferred_construction_evidence_survives_extraction_and_merge_in_both_orders() {
    for reverse in [false, true] {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut packages = Packages::new();
        let provider = named(7, "class Box[T](val value: T)", &mut store, &mut packages);
        let text = "class Use { def explicit(): Any = new Box[Int](7); def inferred(): Any = new Box(true); def read(): Int = new Box(7).value; def bad(): Any = new Box[Int](false) }";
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
        let mut arena = prepare_generic_sources(&sources, &mut store, defs, &packages);
        let (body, report) = sources
            .check_class_body(
                caller.classes()[0].symbol,
                &mut store,
                defs,
                &packages,
                &mut arena,
                NoResolver,
            )
            .into_parts();
        assert_eq!(report.errors.len(), 1, "{report:?}");
        let bindings = body.bindings().unwrap();
        let mut merged = crate::core::SourceTypedIndex::new();
        merged.merge(bindings.clone()).unwrap();
        merged.merge(bindings.clone()).unwrap();
        let mut observed = Vec::new();
        for (tree, node) in caller.ast().iter() {
            let TreeKind::Apply(call) = &node.kind else {
                continue;
            };
            let Some(callee) = bindings.get(caller.source(), call.function) else {
                assert!(bindings.get(caller.source(), tree).is_none());
                continue;
            };
            let evidence = bindings.constructor_instantiation(callee).unwrap();
            assert_eq!(merged.constructor_instantiation(callee), Some(evidence));
            assert_eq!(evidence.constructor, provider.classes()[0].constructor);
            let crate::core::Type::Method(method) = store.types.get(evidence.callable) else {
                panic!()
            };
            assert_eq!(method.params[0].ty, evidence.arguments[0]);
            let (
                crate::core::Type::Applied {
                    tycon: left,
                    args: a,
                },
                crate::core::Type::Applied {
                    tycon: right,
                    args: b,
                },
            ) = (
                store.types.get(method.result),
                store.types.get(evidence.instance),
            )
            else {
                panic!()
            };
            assert_eq!(a, b);
            assert_eq!(
                store.types.get(*left).reference_symbol(),
                store.types.get(*right).reference_symbol()
            );
            assert_eq!(arena.get(evidence.allocation).ty, evidence.instance);
            assert_eq!(
                store.symbols.info(evidence.constructor),
                &crate::core::SymbolInfo::Complete(evidence.binder)
            );
            observed.push((evidence.origin, evidence.arguments.to_vec()));
        }
        assert_eq!(
            observed,
            vec![
                (crate::core::TypeArgumentOrigin::Explicit, vec![defs.int]),
                (
                    crate::core::TypeArgumentOrigin::Inferred,
                    vec![defs.boolean]
                ),
                (crate::core::TypeArgumentOrigin::Inferred, vec![defs.int])
            ]
        );
    }
}

#[test]
fn retained_generic_constructor_queries_keep_concrete_types_and_canonical_formals() {
    let text = "class Use { def number(): Any = new Box[Int](7); def flag(): Any = new Box[Boolean](true); def inferred(): Any = new Box(8) }";
    for reverse in [false, true] {
        let (index, caller, provider, class, ctor, class_parameter) = {
            let mut store = SemanticStore::new();
            let defs = Definitions::bootstrap(&mut store);
            let mut packages = Packages::new();
            let provider = named(7, "class Box[T](val value: T)", &mut store, &mut packages);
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
            let mut arena = prepare_generic_sources(&sources, &mut store, defs, &packages);
            let (body, report) = sources
                .check_class_body(
                    caller.classes()[0].symbol,
                    &mut store,
                    defs,
                    &packages,
                    &mut arena,
                    NoResolver,
                )
                .into_parts();
            assert!(report.errors.is_empty(), "{report:?}");
            let mut bodies = crate::CheckedClassBodies::default();
            bodies.record(body).unwrap();
            (
                crate::ResolvedMemberIndex::build(&sources, &bodies, &arena, &store),
                caller.source(),
                provider.source(),
                provider.classes()[0].symbol,
                provider.classes()[0].constructor,
                store
                    .source_class_type_parameters(provider.classes()[0].symbol)
                    .unwrap()[0]
                    .symbol,
            )
        };
        let expected = [
            ("Int", crate::core::TypeArgumentOrigin::Explicit),
            ("Boolean", crate::core::TypeArgumentOrigin::Explicit),
            ("Int", crate::core::TypeArgumentOrigin::Inferred),
        ];
        let mut formal = None;
        for ((at, _), (expected, origin)) in text.match_indices("new Box").zip(expected) {
            let name = (at + 4) as u32;
            let cursor = (at + text[at..].find('(').unwrap() + 1) as u32;
            let construction = index.construction_at(caller, name).unwrap();
            assert_eq!(
                (
                    construction.class,
                    construction.constructor,
                    construction.target.source
                ),
                (class, ctor, provider)
            );
            assert_eq!(index.symbol_at(caller, name).unwrap().symbol, class);
            assert!(index.construction_at(caller, name + 3).is_none());
            let help = index.construction_signature_at(caller, cursor).unwrap();
            let substitution = index.construction_instantiation_at(caller, name).unwrap();
            assert_eq!(help.instantiation, Some(substitution));
            assert_eq!(substitution.origin, origin);
            assert_eq!(help.active_parameter, Some(0));
            assert_eq!(&*help.parameters[0].name, "value");
            assert_eq!(&*help.parameters[0].ty.as_named().unwrap().name, expected);
            assert_eq!(
                &*substitution.type_arguments[0].as_named().unwrap().name,
                expected
            );
            let crate::SourceTypeKind::Applied {
                constructor,
                arguments,
            } = &help.instance.kind
            else {
                panic!("{help:?}")
            };
            assert_eq!(constructor.as_named().unwrap().symbol, class);
            assert_eq!(&*arguments[0].as_named().unwrap().name, expected);
            let declaration = help.declarations[0];
            assert_eq!(
                (
                    declaration.class,
                    declaration.constructor,
                    declaration.target.source
                ),
                (class, ctor, provider)
            );
            assert_eq!(declaration.kind, crate::ConstructorParameterKind::Val);
            if let Some(first) = formal {
                assert_eq!(declaration, first)
            } else {
                formal = Some(declaration)
            };
            let args = index.construction_arguments_at(caller, cursor).unwrap();
            assert_eq!(args.written[0].parameter, declaration);
        }
        let declaration = formal.unwrap();
        let (_, original) = index
            .symbol_info_at(provider, declaration.target.name.start())
            .unwrap();
        assert!(
            matches!(&original.signature, crate::SourceSymbolSignature::Value(t) if matches!(t.kind,crate::SourceTypeKind::TypeParameter {symbol,..} if symbol == class_parameter))
        );
    }
}

#[test]
fn generic_navigation_rejects_missing_or_foreign_constructor_evidence() {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let provider = named(7, "class Box[T](val value: T)", &mut store, &mut packages);
    let caller = named(
        2,
        "class Use { def one(): Any = new Box[Int](7); def two(): Any = new Box[Boolean](true) }",
        &mut store,
        &mut packages,
    );
    let sources = NamedClassSources::new([&provider, &caller], &store).unwrap();
    let mut arena = prepare_generic_sources(&sources, &mut store, defs, &packages);
    let (body, report) = sources
        .check_class_body(
            caller.classes()[0].symbol,
            &mut store,
            defs,
            &packages,
            &mut arena,
            NoResolver,
        )
        .into_parts();
    assert!(report.errors.is_empty(), "{report:?}");
    let bindings = body.bindings().unwrap();
    let calls = caller.named().syntax().member_names.constructions();
    let [(first, _), (second, _)] = calls else {
        panic!("{calls:?}")
    };
    let callee = |tree| {
        let TreeKind::Apply(call) = &caller.ast().get(tree).kind else {
            panic!()
        };
        bindings.get(caller.source(), call.function).unwrap()
    };
    assert!(
        crate::source_construction::selected_constructor(&caller, *first, bindings, &arena, &store)
            .is_some()
    );
    let mut missing = crate::core::SourceTypedIndex::new();
    for (tree, _) in caller.ast().iter() {
        if let Some(typed) = bindings.get(caller.source(), tree) {
            missing.insert(caller.source(), tree, typed).unwrap();
        }
    }
    assert!(
        crate::source_construction::selected_constructor(&caller, *first, &missing, &arena, &store)
            .is_none()
    );
    let mut foreign = bindings.clone();
    foreign.record_constructor_instantiation(
        callee(*first),
        bindings
            .constructor_instantiation(callee(*second))
            .unwrap()
            .clone(),
    );
    assert!(
        crate::source_construction::selected_constructor(&caller, *first, &foreign, &arena, &store)
            .is_none()
    );
    assert!(
        crate::source_construction::selected_constructor(
            &caller, *second, &foreign, &arena, &store
        )
        .is_some()
    );
}

fn pending_constructor(
    provider: &str,
    expression: &str,
    reverse: bool,
) -> (crate::IncompleteCallIndex, String) {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let text = format!("class Use {{\n def run(): Any = {expression}\n}}");
    let mut inputs = [
        (SourceId::from_index(7), "Box.scala", provider),
        (SourceId::from_index(2), "Use.scala", text.as_str()),
    ];
    if reverse {
        inputs.reverse();
    }
    let units: Vec<_> = inputs
        .into_iter()
        .map(|(source, name, text)| {
            let (file, issues) = crate::parse_source(source, text, Default::default())
                .unwrap()
                .bind(&mut store.names)
                .prepare_classes_recovering_calls(name, &mut store, &mut packages)
                .into_parts();
            file.unwrap_or_else(|| panic!("{expression}: {issues:?}"))
        })
        .collect();
    let sources = NamedClassSources::new(&units, &store).unwrap();
    prepare_generic_sources(&sources, &mut store, defs, &packages);
    (
        crate::IncompleteCallIndex::from_named_sources(&sources, store, defs, packages),
        text,
    )
}

#[test]
fn unfinished_generic_constructors_keep_four_concrete_formals_and_filter_prefixes() {
    let provider = "class Box[T](val first: T, second: Int, val third: T, var fourth: Int)";
    for reverse in [false, true] {
        for (argument, first, third) in [("Int", "7", "8"), ("Boolean", "true", "false")] {
            for (suffix, slot) in [
                ("".to_owned(), 0),
                (format!("{first},"), 1),
                (format!("{first},1,"), 2),
                (format!("{first},1,{third},"), 3),
            ] {
                let expression = format!("new Box[{argument}]({suffix}");
                let (index, text) = pending_constructor(provider, &expression, reverse);
                let help = index
                    .primary_constructor_at(
                        SourceId::from_index(2),
                        text.rfind('\n').unwrap() as u32,
                    )
                    .unwrap();
                assert_eq!(help.active_parameter, slot);
                assert_eq!(
                    help.type_argument_origin,
                    Some(crate::core::TypeArgumentOrigin::Explicit)
                );
                assert_ne!(help.ty, help.declaration_ty);
                assert_eq!(&*help.type_arguments[0].as_named().unwrap().name, argument);
                assert_eq!(
                    help.parameters
                        .iter()
                        .map(|p| p.ty.as_named().unwrap().name.as_ref())
                        .collect::<Vec<_>>(),
                    [argument, "Int", argument, "Int"]
                );
                assert_eq!(
                    help.declarations.iter().map(|p| p.kind).collect::<Vec<_>>(),
                    [
                        crate::ConstructorParameterKind::Val,
                        crate::ConstructorParameterKind::Plain,
                        crate::ConstructorParameterKind::Val,
                        crate::ConstructorParameterKind::Var
                    ]
                );
                let crate::SourceTypeKind::Applied {
                    constructor,
                    arguments,
                } = &help.instance.kind
                else {
                    panic!("{help:?}")
                };
                assert_eq!(&*constructor.as_named().unwrap().name, "Box");
                assert_eq!(&*arguments[0].as_named().unwrap().name, argument);
            }
        }
        for expression in [
            "new Box(",
            "new Box(7,",
            "new Box[Int](7,1,false,",
            "new Box[Int](first = ",
        ] {
            let (index, text) = pending_constructor(provider, expression, reverse);
            assert!(
                index
                    .primary_constructor_at(
                        SourceId::from_index(2),
                        text.rfind('\n').unwrap() as u32
                    )
                    .is_none(),
                "{expression}"
            );
        }
        let (index, text) = pending_constructor(
            "class Limited[T <: Int](val value: T)",
            "new Limited[Boolean](",
            reverse,
        );
        assert!(
            index
                .primary_constructor_at(SourceId::from_index(2), text.rfind('\n').unwrap() as u32)
                .is_none()
        );
    }
}

#[test]
fn a_generic_constructor_field_needs_its_own_completed_declaration_type() {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let text = "class Box[T](val value: T)";
    let file = named(7, text, &mut store, &mut packages);
    let sources = NamedClassSources::new([&file], &store).unwrap();
    sources
        .complete_constructor_signature(file.classes()[0].symbol, &mut store, defs, &packages)
        .unwrap();
    let at = text.find("value").unwrap() as u32;
    let before =
        crate::ResolvedMemberIndex::build(&sources, &Default::default(), &AstArena::new(), &store);
    let field = before.symbol_at(file.source(), at).unwrap().symbol;
    assert!(matches!(
        store.symbols.info(field),
        crate::core::SymbolInfo::Missing
    ));
    assert!(before.symbol_info_at(file.source(), at).is_none());
    let arena = prepare_generic_sources(&sources, &mut store, defs, &packages);
    let after = crate::ResolvedMemberIndex::build(&sources, &Default::default(), &arena, &store);
    let (_, info) = after.symbol_info_at(file.source(), at).unwrap();
    let crate::SourceSymbolSignature::Value(ty) = &info.signature else {
        panic!()
    };
    let parameter = store
        .source_class_type_parameters(file.classes()[0].symbol)
        .unwrap()[0]
        .symbol;
    assert!(
        matches!(ty.kind,crate::SourceTypeKind::TypeParameter {symbol,..} if symbol==parameter)
    );
}
