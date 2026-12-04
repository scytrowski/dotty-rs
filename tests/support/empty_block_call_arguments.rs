use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2543);
const SIMPLE: &str = "{if (flag) x else this.seed}";

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "EmptyBlockArguments.scala",
        SOURCE_ID,
    )
    .unwrap_or_else(|error| panic!("{error:?}\n{text}"))
}

#[test]
fn empty_block_arguments_work_in_standalone_and_call_argument_positions() {
    let text = super::if_call_arguments::source("Int", SIMPLE, false, 0);
    emit(
        &text
            .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
            .replace(",target: Target", ""),
    );
    emit(&text);
}

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}

fn literal(ty: &str) -> &str {
    match ty {
        "Int" => "-2147483648",
        "Boolean" => "false",
        "Long" => "-9223372036854775808L",
        "Float" => "-0.0f",
        "Double" => "-0.0d",
        _ => unreachable!(),
    }
}

#[test]
fn empty_block_arguments_preserve_two_genuine_empty_block_nodes_and_literal_bits() {
    use dotty_tasty::tasty::{
        BLOCK_TAG, DEFDEF_TAG, DOUBLECONST_TAG, FALSECONST_TAG, FLOATCONST_TAG, INTCONST_TAG,
        LONGCONST_TAG, RawTree, TastyFile, TermValue,
    };
    for (ty, tag, value) in [
        ("Int", INTCONST_TAG, Some(TermValue::Int(i32::MIN))),
        ("Boolean", FALSECONST_TAG, None),
        ("Long", LONGCONST_TAG, Some(TermValue::LongInt(i64::MIN))),
        ("Float", FLOATCONST_TAG, Some(TermValue::Int(i32::MIN))),
        (
            "Double",
            DOUBLECONST_TAG,
            Some(TermValue::LongInt(i64::MIN)),
        ),
    ] {
        let output = emit(&super::if_call_arguments::source(
            ty,
            &format!("{{{{{}}}}}", literal(ty)),
            false,
            0,
        ));
        let f = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
        let index = f.ast_address_index().unwrap();
        let method = index
            .iter()
            .filter(|n| n.tag == DEFDEF_TAG)
            .find(|n| f.render_name(n.decode_defdef_body().unwrap().name).unwrap() == "call")
            .unwrap()
            .decode_defdef_body()
            .unwrap();
        let RawTree::LengthNode(app) = method.rhs.unwrap() else {
            panic!()
        };
        let app = app.decode_apply().unwrap();
        assert_eq!(app.arguments.len(), 1);
        let mut tree = app.arguments[0].clone();
        for _ in 0..2 {
            let RawTree::LengthNode(block) = tree else {
                panic!()
            };
            assert_eq!(block.tag, BLOCK_TAG);
            let block = block.decode_block().unwrap();
            assert!(block.stats.is_empty());
            tree = block.expression;
        }
        let RawTree::Leaf(leaf) = tree else { panic!() };
        assert_eq!(leaf.tag, tag);
        if let Some(value) = value {
            assert_eq!(leaf.value, value);
        }
    }
}

#[test]
fn empty_block_arguments_preserve_descriptors_code_frames_bounds_and_composition() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    let code = |output: &dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts| {
        let f = ClassFile::decode(&mut Reader::new(output.classes()[1].classfile_bytes())).unwrap();
        let m = f
            .methods
            .iter()
            .find(|m| f.constant_pool.utf8(m.name_index) == Ok("call"))
            .unwrap();
        let [Attribute::Code(c)] = m.attributes.as_slice() else {
            panic!()
        };
        let frames: Vec<_> = c
            .attributes
            .iter()
            .map(|a| {
                let Attribute::Other(a) = a else { panic!() };
                (
                    f.constant_pool.utf8(a.name_index).unwrap().to_owned(),
                    a.bytes.to_vec(),
                )
            })
            .collect();
        (
            f.constant_pool.utf8(m.descriptor_index).unwrap().to_owned(),
            c.max_stack,
            c.max_locals,
            c.code.to_vec(),
            frames,
        )
    };
    for (ty, _, _) in super::if_call_arguments::TYPES {
        let ascribed = format!("(if (flag) x else this.seed):{ty}");
        for (expression, control) in [
            ("x", "x"),
            ("this.seed", "this.seed"),
            (literal(ty), literal(ty)),
            ("if (flag) x else this.seed", "if (flag) x else this.seed"),
            (&ascribed, &ascribed),
            (
                "if (flag && other) {x} else {this.seed}",
                "if (flag && other) x else this.seed",
            ),
        ] {
            for injected in [false, true] {
                for style in 0..6 {
                    let output = emit(&super::if_call_arguments::source(
                        ty,
                        &format!("{{{{{expression}}}}}"),
                        injected,
                        style,
                    ));
                    let mut control_source =
                        super::if_call_arguments::source(ty, control, injected, style);
                    if ["x", "this.seed", literal(ty)].contains(&control) {
                        control_source = control_source.replace(&format!("({control})"), control);
                    }
                    assert_eq!(code(&output), code(&emit(&control_source)));
                    let again = emit(&super::if_call_arguments::source(
                        ty,
                        &format!("{{{{{expression}}}}}"),
                        injected,
                        style,
                    ));
                    for (a, b) in output.classes().iter().zip(again.classes()) {
                        assert_eq!(a.classfile_bytes(), b.classfile_bytes());
                        assert_eq!(a.tasty_bytes(), b.tasty_bytes());
                    }
                }
            }
        }
        for (selector, _, _) in super::if_call_arguments::TYPES {
            for injected in [false, true] {
                for style in 0..6 {
                    let output = emit(&source(
                        selector,
                        ty,
                        "{{({x}) match {case _ => {value}}}}",
                        injected,
                        style,
                    ));
                    assert_eq!(
                        code(&output),
                        code(&emit(&source(
                            selector,
                            ty,
                            "x match {case _ => value}",
                            injected,
                            style
                        )))
                    );
                }
            }
        }
        let text = super::if_call_arguments::source(ty, "{{if (flag) x else this.seed}}", false, 0)
            .replace(
                &format!("def accept(b: {ty}): {ty} = b"),
                &format!("def accept(b: {ty}): Unit = {{}}"),
            )
            .replace(&format!("target: Target): {ty}"), "target: Target): Unit");
        emit(&text);
    }
    for (ty, expression, control) in [
        ("Int", "{x + this.seed}", "x + this.seed"),
        ("Int", "{(1 / x) & 255}", "(1 / x) & 255"),
        ("Boolean", "{x && this.seed}", "x && this.seed"),
        ("Boolean", "{!(x ^ this.seed)}", "!(x ^ this.seed)"),
    ] {
        emit(&super::if_call_arguments::source(ty, expression, false, 0));
        emit(&super::if_call_arguments::source(ty, control, false, 0));
    }
}

#[test]
fn empty_block_arguments_preserve_exact_selector_stores_and_read_only_code_rejection() {
    super::typed_match_fallbacks::authenticate_single_case_code(
        |_| "{{x match {case _ => {value}}}}".to_owned(),
        SOURCE_ID,
        "EmptyBlockArguments.scala",
    );
}

#[test]
fn empty_block_arguments_authenticate_bindings_types_cycles_and_statement_exclusions() {
    use dotty::core::{
        SymbolId, TreeId,
        ast::{AstArena, TreeKind, Typed, Untyped},
    };
    use dotty_tasty_pickler::{
        ClassStatePicklePlan, PickleError, PickleLimits, ProjectionLimits, SourceTypedBindings,
    };
    struct Changed<'a>(
        &'a dyn SourceTypedBindings,
        TreeId<Untyped>,
        Option<TreeId<Typed>>,
    );
    impl SourceTypedBindings for Changed<'_> {
        fn typed_at(&self, source: SourceId, tree: TreeId<Untyped>) -> Option<TreeId<Typed>> {
            if tree == self.1 {
                self.2
            } else {
                self.0.typed_at(source, tree)
            }
        }
        fn planned_class_symbols(&self) -> &[SymbolId] {
            self.0.planned_class_symbols()
        }
        fn planned_method_symbols(&self) -> &[SymbolId] {
            self.0.planned_method_symbols()
        }
    }
    for (ty, _, _) in super::if_call_arguments::TYPES {
        let text = super::if_call_arguments::source(ty, "{{x}}", true, 0);
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
            &text,"EmptyBlockArguments.scala",SOURCE_ID,|batch| {
                let checked=batch.classes[1].tasty_plan;let raw=checked.plan();let before=raw.store.checkpoint();
                let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};let argument=call.args[0];
                let TreeKind::Block(outer)=&raw.typed_ast.get(argument).kind else {panic!()};let TreeKind::Block(inner)=&raw.typed_ast.get(outer.expr).kind else {panic!()};
                for target in [argument,outer.expr,inner.expr] {
                    let removed=raw.source_ast.iter().find_map(|(id,node)| {
                        (raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(target) && matches!(node.kind,TreeKind::Block(_)|TreeKind::Ident(_))).then_some(id)
                    }).unwrap();
                    for replacement in [None,Some(root)] {
                        let changed=Changed(raw.typed_bindings,removed,replacement);
                        let candidate=ClassStatePicklePlan{typed_bindings:&changed,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                        assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual,..}) if tree==removed && actual==replacement));assert_eq!(before,raw.store.checkpoint());
                    }
                }
                for mutation in 0..3 {
                    let mut ast=AstArena::<Typed>::new();for (_,node) in raw.typed_ast.iter(){ast.alloc(node.clone());}
                    if mutation==0 {ast.get_mut(argument).ty=raw.definitions.unit;}
                    else {let TreeKind::Block(b)=&mut ast.get_mut(argument).kind else {panic!()};if mutation==1 {b.stats.push(inner.expr);} else {b.expr=argument;}}
                    let candidate=ClassStatePicklePlan{typed_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                    match mutation {0=>assert!(matches!(error,PickleError::BodyType{tree,..} if tree==argument)),1=>assert!(matches!(error,PickleError::Unsupported{..})),2=>assert!(matches!(error,PickleError::RepeatedExpression{tree} if tree==argument)),_=>unreachable!()};assert_eq!(before,raw.store.checkpoint());
                }
                let source_block=raw.source_ast.iter().find_map(|(id,node)|(raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(argument) && matches!(node.kind,TreeKind::Block(_))).then_some(id)).unwrap();
                for cycle in [false,true] {
                    let mut ast=AstArena::<Untyped>::new();for (_,node) in raw.source_ast.iter(){ast.alloc(node.clone());}
                    let TreeKind::Block(b)=&mut ast.get_mut(source_block).kind else {panic!()};if cycle {b.expr=source_block;} else {b.stats.push(b.expr);}
                    let candidate=ClassStatePicklePlan{source_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                    assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::Unsupported{..})));assert_eq!(before,raw.store.checkpoint());
                }
                for projection in [ProjectionLimits{max_items:1,..Default::default()},ProjectionLimits{max_expression_depth:1,..Default::default()}] {
                    assert!(matches!(checked.pickle_with_limits(PickleLimits{projection,..Default::default()}),Err(PickleError::LimitExceeded{..})));assert_eq!(before,raw.store.checkpoint());
                }
                checked.pickle().unwrap();
            }
        ).unwrap();
        for expression in [
            "{0;x}",
            "{val local=x;local}",
            "{this.seed=x;x}",
            "{target.accept(x)}",
            "{return x}",
            "{}",
            "{target}",
        ] {
            assert!(
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &super::if_call_arguments::source(ty, expression, false, 0),
                    "Bounds.scala",
                    SOURCE_ID
                )
                .is_err(),
                "{ty}/{expression}"
            );
        }
    }
}
