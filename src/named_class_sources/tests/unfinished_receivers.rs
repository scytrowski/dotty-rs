use super::*;

pub(super) fn probe(
    provider: &str,
    expression: &str,
    receiver: &str,
    reverse: bool,
) -> (crate::IncompleteCallIndex, String) {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let text = format!("class Use {{\n def run(b: {receiver}): Any = {expression}\n}}");
    let mut inputs = [
        (SourceId::from_index(7), "Box.scala", provider),
        (SourceId::from_index(2), "Use.scala", text.as_str()),
    ];
    if reverse {
        inputs.reverse();
    }
    let mut units = Vec::new();
    for (source, filename, text) in inputs {
        units.push(
            crate::parse_source(source, text, Default::default())
                .unwrap()
                .bind(&mut store.names)
                .prepare_classes_recovering_calls(filename, &mut store, &mut packages)
                .into_parts()
                .0
                .unwrap(),
        );
    }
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
    assert!(
        headers.failures.is_empty() && headers.blockages.is_empty(),
        "{headers:?}"
    );
    let selection = sources.member_signatures(headers.ready, &store).unwrap();
    let mut signatures = crate::MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    signatures.complete_all(NoResolver);
    let signatures = signatures.finish();
    assert!(
        signatures.failures.is_empty() && signatures.blockages.is_empty(),
        "{signatures:?}"
    );
    (
        crate::IncompleteCallIndex::from_named_sources(&sources, store, defs, packages),
        text,
    )
}

#[test]
fn first_list_retains_concrete_receiver_types_and_original_declaration_identity() {
    let provider = "class Box[T] { def keep(x: T, y: Int): T = x }";
    for reverse in [false, true] {
        for (receiver, expected) in [("Box[Int]", "Int"), ("Box[Boolean]", "Boolean")] {
            let (index, text) = probe(provider, "b.keep(", receiver, reverse);
            let cursor = text.find("b.keep(").unwrap() + "b.keep(".len();
            let help = index.at(SourceId::from_index(2), cursor as u32).unwrap();
            let [candidate] = &*help.candidates else {
                panic!()
            };
            assert_eq!(candidate.active_parameter, Some(0));
            assert_eq!(candidate.target.source, SourceId::from_index(7));
            assert_eq!(
                &*candidate.parameters[0].ty.as_named().unwrap().name,
                expected
            );
            assert_eq!(&*candidate.parameters[1].ty.as_named().unwrap().name, "Int");
            assert_eq!(&*candidate.result.as_named().unwrap().name, expected);
            assert_ne!(candidate.receiver_ty, candidate.declaration_ty);
            assert_eq!(candidate.ty, candidate.receiver_ty);
            assert!(candidate.type_arguments.is_empty());
            assert_eq!(candidate.type_argument_origin, None);
            assert_eq!(
                &provider
                    [candidate.target.name.start() as usize..candidate.target.name.end() as usize],
                "keep"
            );
        }
    }
}

#[test]
fn four_parameter_overloads_narrow_on_the_third_argument_without_losing_earlier_slots() {
    let provider = "class Box[T] { def pick(a: T, b: Int, n: Int, tail: Boolean): T = a; def pick(a: T, b: Int, flag: Boolean, tail: Int): T = a }";
    for reverse in [false, true] {
        for (receiver, first, expected) in [
            ("Box[Int]", "7", "Int"),
            ("Box[Boolean]", "true", "Boolean"),
        ] {
            for (third, selected, last_type) in [("8", 0, "Boolean"), ("false", 1, "Int")] {
                let expression = format!("b.pick({first},1,{third},");
                let (index, text) = probe(provider, &expression, receiver, reverse);
                let method_names: Vec<_> = provider
                    .match_indices("def pick")
                    .map(|(i, _)| (i + 4) as u32)
                    .collect();
                let start = text.find(&expression).unwrap();
                for (offset, slot, count) in [
                    ("b.pick(".len(), 0, 2),
                    (format!("b.pick({first},").len(), 1, 2),
                    (format!("b.pick({first},1,").len(), 2, 2),
                    (expression.len(), 3, 1),
                ] {
                    let help = index
                        .at(SourceId::from_index(2), (start + offset) as u32)
                        .unwrap();
                    assert_eq!(help.active_parameter, slot);
                    assert_eq!(help.candidates.len(), count);
                    for candidate in &help.candidates {
                        assert_eq!(
                            &*candidate.parameters[0].ty.as_named().unwrap().name,
                            expected
                        );
                        assert_eq!(&*candidate.result.as_named().unwrap().name, expected);
                        assert_eq!(candidate.active_parameter, Some(slot));
                    }
                    if count == 2 {
                        assert_eq!(
                            help.candidates
                                .iter()
                                .map(|c| c.target.name.start())
                                .collect::<Vec<_>>(),
                            method_names
                        );
                    } else {
                        assert_eq!(
                            help.candidates[0].target.name.start(),
                            method_names[selected]
                        );
                        assert_eq!(
                            &*help.candidates[0].parameters[3].ty.as_named().unwrap().name,
                            last_type
                        );
                    }
                }
            }
        }
        for expression in ["b.pick(false,", "b.pick(7,false,", "b.pick(7,1,7,9,"] {
            let (index, text) = probe(provider, expression, "Box[Int]", reverse);
            let cursor = text.find(expression).unwrap() + expression.len();
            assert!(
                index.at(SourceId::from_index(2), cursor as u32).is_none(),
                "{expression}"
            );
        }
    }
}

#[test]
fn inherited_and_named_candidates_use_the_concrete_receiver_and_canonical_formals() {
    let provider = "class Base[T] { def pair(first: T, second: Int, third: Boolean, tail: Int): T = first }; class Leaf extends Base[Int]";
    for reverse in [false, true] {
        let expression = "b.pair(tail = 1, first = 7,";
        let (index, text) = probe(provider, expression, "Leaf", reverse);
        let cursor = text.find(expression).unwrap() + expression.len();
        let help = index.at(SourceId::from_index(2), cursor as u32).unwrap();
        let [candidate] = &*help.candidates else {
            panic!()
        };
        assert_eq!(
            candidate.target.name.start(),
            provider.find("pair").unwrap() as u32
        );
        assert_eq!(help.active_parameter, 2);
        assert_eq!(candidate.active_parameter, Some(1));
        assert_eq!(&*candidate.parameters[0].ty.as_named().unwrap().name, "Int");
        assert_eq!(&*candidate.result.as_named().unwrap().name, "Int");
        for expression in ["b.pair(first = false,", "b.pair(missing = 1,"] {
            let (index, text) = probe(provider, expression, "Leaf", reverse);
            let cursor = text.find(expression).unwrap() + expression.len();
            assert!(
                index.at(SourceId::from_index(2), cursor as u32).is_none(),
                "{expression}"
            );
        }
    }
}

#[test]
fn explicit_method_arguments_keep_the_receiver_binder_and_substituted_bounds() {
    let provider = "class Box[T] { def choose[U](x: T, y: U)(z: Int): T = x; def bounded[U <: T](x: U, y: T): T = y; def shadow[T](x: T, y: Int): T = x }";
    for reverse in [false, true] {
        for (expression, receiver, result, arg, first) in [
            ("b.choose[Boolean](", "Box[Int]", "Int", "Boolean", "Int"),
            (
                "b.choose[Int](",
                "Box[Boolean]",
                "Boolean",
                "Int",
                "Boolean",
            ),
            ("b.bounded[Int](", "Box[Int]", "Int", "Int", "Int"),
            (
                "b.shadow[Boolean](",
                "Box[Int]",
                "Boolean",
                "Boolean",
                "Boolean",
            ),
        ] {
            let (index, text) = probe(provider, expression, receiver, reverse);
            let cursor = text.find(expression).unwrap() + expression.len();
            let help = index.at(SourceId::from_index(2), cursor as u32).unwrap();
            let [candidate] = &*help.candidates else {
                panic!()
            };
            if !expression.contains("shadow") {
                assert_ne!(candidate.receiver_ty, candidate.declaration_ty);
            }
            assert_ne!(candidate.ty, candidate.receiver_ty);
            assert_eq!(
                candidate.type_argument_origin,
                Some(crate::core::TypeArgumentOrigin::Explicit)
            );
            assert_eq!(candidate.type_arguments.len(), 1);
            assert_eq!(&*candidate.type_arguments[0].as_named().unwrap().name, arg);
            assert_eq!(&*candidate.parameters[0].ty.as_named().unwrap().name, first);
            assert_eq!(&*candidate.result.as_named().unwrap().name, result);
            assert_eq!(candidate.target.source, SourceId::from_index(7));
            if expression.contains("choose") {
                assert_eq!(&*candidate.parameters[1].ty.as_named().unwrap().name, arg);
                assert_eq!(candidate.clauses.len(), 2);
            }
        }
        // Missing type arguments cannot be inferred from an unfinished clause,
        // and receiver adaptation must participate in explicit bound checking.
        for expression in [
            "b.choose(",
            "b.bounded[Boolean](",
            "b.choose[Int,Boolean](",
            "b.bounded[Int](false,",
        ] {
            let (index, text) = probe(provider, expression, "Box[Int]", reverse);
            let cursor = text.find(expression).unwrap() + expression.len();
            assert!(
                index.at(SourceId::from_index(2), cursor as u32).is_none(),
                "{expression}"
            );
        }
    }
}

#[test]
fn completed_prefixes_retain_receiver_and_method_types_in_later_and_contextual_lists() {
    let provider = "class Box[T] { def choose[U](x: T, y: U)(z: Int)(using n: Int): T = x; def empty()()(x: T): T = x; def value(x: T): T = x; def ambiguous(x: T)(y: Int): T = x; def ambiguous(x: T)(y: Boolean): T = x }";
    for reverse in [false, true] {
        for (expression, receiver, clause, origin, result, arg) in [
            (
                "b.choose[Boolean](7,true)(",
                "Box[Int]",
                1,
                crate::core::TypeArgumentOrigin::Explicit,
                "Int",
                "Boolean",
            ),
            (
                "b.choose(7,true)(",
                "Box[Int]",
                1,
                crate::core::TypeArgumentOrigin::Inferred,
                "Int",
                "Boolean",
            ),
            (
                "b.choose[Int](true,7)(1)(using ",
                "Box[Boolean]",
                2,
                crate::core::TypeArgumentOrigin::Explicit,
                "Boolean",
                "Int",
            ),
            (
                "b.choose(true,7)(1)(using ",
                "Box[Boolean]",
                2,
                crate::core::TypeArgumentOrigin::Inferred,
                "Boolean",
                "Int",
            ),
            (
                "b.choose(b.value(7),true)(",
                "Box[Int]",
                1,
                crate::core::TypeArgumentOrigin::Inferred,
                "Int",
                "Boolean",
            ),
        ] {
            let (index, text) = probe(provider, expression, receiver, reverse);
            let start = text.find(expression).unwrap();
            let help = index
                .at(SourceId::from_index(2), (start + expression.len()) as u32)
                .unwrap();
            let [candidate] = &*help.candidates else {
                panic!()
            };
            assert_eq!(candidate.active_clause, clause);
            assert_eq!(candidate.active_parameter, Some(0));
            assert_eq!(candidate.type_argument_origin, Some(origin));
            assert_eq!(&*candidate.type_arguments[0].as_named().unwrap().name, arg);
            assert_eq!(
                &*candidate.clauses[0].parameters[0]
                    .ty
                    .as_named()
                    .unwrap()
                    .name,
                result
            );
            assert_eq!(
                &*candidate.clauses[0].parameters[1]
                    .ty
                    .as_named()
                    .unwrap()
                    .name,
                arg
            );
            assert_eq!(&*candidate.result.as_named().unwrap().name, result);
            assert_eq!(
                candidate.clauses[2].kind,
                crate::core::MethodKind::Contextual
            );
            let first = start + expression.find('(').unwrap() + 1;
            let earlier = index.at(SourceId::from_index(2), first as u32).unwrap();
            assert!(std::ptr::eq(
                candidate.signature,
                earlier.candidates[0].signature
            ));
            if expression.contains("value") {
                let inner = start + expression.find("value(").unwrap() + 6;
                let inner = index.at(SourceId::from_index(2), inner as u32).unwrap();
                assert_eq!(&*inner.candidates[0].name, "value");
                assert_eq!(&*inner.candidates[0].result.as_named().unwrap().name, "Int");
            }
        }
        let expression = "b.empty()(";
        let (index, text) = probe(provider, expression, "Box[Int]", reverse);
        let start = text.find(expression).unwrap();
        let help = index
            .at(SourceId::from_index(2), (start + expression.len()) as u32)
            .unwrap();
        let candidate = &help.candidates[0];
        assert_eq!(
            (candidate.active_clause, candidate.active_parameter),
            (1, None)
        );
        assert_eq!(&*candidate.result.as_named().unwrap().name, "Int");
        let earlier = index
            .at(SourceId::from_index(2), (start + "b.empty(".len()) as u32)
            .unwrap();
        assert!(std::ptr::eq(
            candidate.signature,
            earlier.candidates[0].signature
        ));
        for expression in [
            "b.choose[Boolean](false,true)(",
            "b.choose(7,true)(false)(using ",
            "b.ambiguous(7)(",
            "b.choose(7,true)(z = ",
        ] {
            let (index, text) = probe(provider, expression, "Box[Int]", reverse);
            let cursor = text.find(expression).unwrap() + expression.len();
            assert!(
                index.at(SourceId::from_index(2), cursor as u32).is_none(),
                "{expression}"
            );
        }
    }
}

#[test]
fn explicit_generic_overloads_preserve_all_four_slots_and_narrow_on_the_third() {
    let provider = "class Box[R] { def pick[T](a: R, b: T, flag: Boolean, last: R): T = b; def pick[T](a: R, b: T, n: Int, last: R): T = b }; class Leaf extends Box[Int]";
    for reverse in [false, true] {
        for receiver in ["Box[Int]", "Leaf"] {
            for (third, selected) in [("false", 0), ("3", 1)] {
                let expression = format!("b.pick[Boolean](7,true,{third},");
                let (index, text) = probe(provider, &expression, receiver, reverse);
                let start = text.find(&expression).unwrap();
                for (prefix, slot, count) in [
                    ("b.pick[Boolean](".len(), 0, 2),
                    ("b.pick[Boolean](7,".len(), 1, 2),
                    ("b.pick[Boolean](7,true,".len(), 2, 2),
                    (expression.len(), 3, 1),
                ] {
                    let help = index
                        .at(SourceId::from_index(2), (start + prefix) as u32)
                        .unwrap();
                    assert_eq!(help.candidates.len(), count);
                    for candidate in &help.candidates {
                        assert_eq!(candidate.active_parameter, Some(slot));
                        assert_eq!(candidate.parameters.len(), 4);
                        assert_eq!(&*candidate.parameters[0].ty.as_named().unwrap().name, "Int");
                        assert_eq!(
                            &*candidate.parameters[1].ty.as_named().unwrap().name,
                            "Boolean"
                        );
                        assert_eq!(&*candidate.parameters[3].ty.as_named().unwrap().name, "Int");
                        assert_eq!(&*candidate.result.as_named().unwrap().name, "Boolean");
                        assert_eq!(
                            candidate.type_argument_origin,
                            Some(crate::core::TypeArgumentOrigin::Explicit)
                        );
                        assert_eq!(
                            &*candidate.type_arguments[0].as_named().unwrap().name,
                            "Boolean"
                        );
                        assert_ne!(candidate.receiver_ty, candidate.declaration_ty);
                        assert_ne!(candidate.ty, candidate.receiver_ty);
                    }
                    if count == 1 {
                        assert_eq!(
                            help.candidates[0].target.name.start(),
                            (provider.match_indices("def pick").nth(selected).unwrap().0 + 4)
                                as u32
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn provisional_explicit_overloads_filter_type_arity_bounds_and_completed_value_prefixes() {
    let provider = "class Box[R] { def pick[T <: R](a: T, b: R): R = b; def pick[T <: Boolean](a: T, b: Int): T = a }";
    for reverse in [false, true] {
        let expression = "b.pick[Boolean](";
        let (index, text) = probe(provider, expression, "Box[Int]", reverse);
        let help = index
            .at(
                SourceId::from_index(2),
                (text.find(expression).unwrap() + expression.len()) as u32,
            )
            .unwrap();
        assert_eq!(help.candidates.len(), 1);
        assert_eq!(
            &*help.candidates[0].result.as_named().unwrap().name,
            "Boolean"
        );
        for expression in ["b.pick[Int,Boolean](", "b.pick[Boolean](7,"] {
            let (index, text) = probe(provider, expression, "Box[Int]", reverse);
            assert!(
                index
                    .at(
                        SourceId::from_index(2),
                        (text.find(expression).unwrap() + expression.len()) as u32
                    )
                    .is_none()
            );
        }
    }
}

#[test]
fn a_completed_explicit_overload_prefix_keeps_later_and_contextual_clauses() {
    let provider = "class Box[R] { def pick[T](a: R, b: T, flag: Boolean, last: Int)(next: T)(using n: Int): T = next; def pick[T](a: R, b: T, flag: Int, last: Int)(next: T)(using n: Int): T = next }";
    for reverse in [false, true] {
        for (expression, clause, expected) in [
            ("b.pick[Boolean](7,true,false,2)(", 1, "Boolean"),
            ("b.pick[Boolean](7,true,false,2)(true)(using ", 2, "Int"),
        ] {
            let (index, text) = probe(provider, expression, "Box[Int]", reverse);
            let help = index
                .at(
                    SourceId::from_index(2),
                    (text.find(expression).unwrap() + expression.len()) as u32,
                )
                .unwrap();
            let [candidate] = &*help.candidates else {
                panic!()
            };
            assert_eq!(candidate.active_clause, clause);
            assert_eq!(candidate.active_parameter, Some(0));
            assert_eq!(candidate.clauses.len(), 3);
            assert_eq!(
                &*candidate.parameters[0].ty.as_named().unwrap().name,
                expected
            );
            assert_eq!(&*candidate.result.as_named().unwrap().name, "Boolean");
            assert_eq!(
                candidate.type_argument_origin,
                Some(crate::core::TypeArgumentOrigin::Explicit)
            );
        }
    }
}

#[test]
fn named_generic_prefixes_keep_all_formal_slots() {
    let provider = "class Box[R] { def choose[T](value: R, result: T, flag: Boolean, last: Int): T = result; def choose[T](value: R, result: T, count: Int, last: Int): T = result }";
    for reverse in [false, true] {
        for (prefix, formal, candidates) in [
            ("b.choose[Boolean](last = ", 3, 2),
            ("b.choose[Boolean](last = 2, flag = ", 2, 1),
            ("b.choose[Boolean](last = 2, flag = true, result = ", 1, 1),
            (
                "b.choose[Boolean](last = 2, flag = true, result = true, value = ",
                0,
                1,
            ),
        ] {
            let (index, text) = probe(provider, prefix, "Box[Int]", reverse);
            let help = index
                .at(
                    SourceId::from_index(2),
                    (text.find(prefix).unwrap() + prefix.len()) as u32,
                )
                .unwrap();
            assert_eq!(help.candidates.len(), candidates, "{prefix}");
            for candidate in &help.candidates {
                assert_eq!(candidate.active_parameter, Some(formal), "{prefix}");
                assert_eq!(candidate.parameters.len(), 4);
                assert_eq!(&*candidate.parameters[0].ty.as_named().unwrap().name, "Int");
                assert_eq!(
                    &*candidate.parameters[1].ty.as_named().unwrap().name,
                    "Boolean"
                );
                assert_eq!(&*candidate.result.as_named().unwrap().name, "Boolean");
                assert_eq!(
                    candidate.type_argument_origin,
                    Some(crate::core::TypeArgumentOrigin::Explicit)
                );
            }
        }
    }
}
