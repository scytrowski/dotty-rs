use super::if_call_arguments::{TYPES, source};
use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2520);
const SIMPLE: &str = "flag match {case true => x;case false => this.seed}";

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(text, "MatchArguments.scala", SOURCE_ID)
        .unwrap()
}

#[test]
fn boolean_match_argument_retains_match_inside_tasty_apply() {
    use dotty_tasty::tasty::{APPLY_TAG, MATCH_TAG, TastyFile};
    let output = emit(&source("Int", SIMPLE, false, 0));
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let index = file.ast_address_index().unwrap();
    assert!(index.iter().any(|node| {
        node.tag == APPLY_TAG
            && index
                .children_of(node.offset as u32)
                .any(|child| child.tag == MATCH_TAG)
    }));
    assert_eq!(output.classes().len(), 2);
}

fn forms(ty: &str) -> Vec<String> {
    vec![
        SIMPLE.into(),
        "flag match {case false => this.seed;case true => x}".into(),
        format!("({SIMPLE}):{ty}"),
        "flag match {case true => (other match {case false => x;case true => this.seed});case false => x}".into(),
        "(flag match {case true => other;case false => !other}) match {case false => this.seed;case true => x}".into(),
    ]
}

#[test]
fn boolean_match_arguments_compose_across_categories_receivers_and_slots() {
    for (ty, _, _) in TYPES {
        for expression in forms(ty) {
            for injected in [false, true] {
                for style in 0..6 {
                    emit(&source(ty, &expression, injected, style));
                }
            }
        }
    }
}

#[test]
fn boolean_match_arguments_reject_malformed_plans_without_mutating_the_session() {
    use dotty::core::{
        SymbolId, TreeId,
        ast::{AstArena, TreeKind, Typed, Untyped, UntypedNode},
    };
    use dotty_tasty_pickler::{
        ClassStatePicklePlan, PickleError, PickleLimits, ProjectionLimits, SourceTypedBindings,
    };
    struct Missing<'a>(&'a dyn SourceTypedBindings, TreeId<Untyped>);
    impl SourceTypedBindings for Missing<'_> {
        fn typed_at(&self, source: SourceId, tree: TreeId<Untyped>) -> Option<TreeId<Typed>> {
            (tree != self.1)
                .then(|| self.0.typed_at(source, tree))
                .flatten()
        }
        fn planned_class_symbols(&self) -> &[SymbolId] {
            self.0.planned_class_symbols()
        }
        fn planned_method_symbols(&self) -> &[SymbolId] {
            self.0.planned_method_symbols()
        }
    }
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&source("Int", SIMPLE, false, 0), "MatchArguments.scala", SOURCE_ID, |batch| {
        let checked = batch.classes[1].tasty_plan;
        let raw = checked.plan();
        let before = raw.store.checkpoint();
        let root = batch.jvm_unit.classes[1].methods[0].body.unwrap();
        let TreeKind::Apply(call) = &raw.typed_ast.get(root).kind else {panic!()};
        let argument = call.args[0];
        let TreeKind::Match(matched) = &raw.typed_ast.get(argument).kind else {panic!()};
        let first = matched.cases[0];
        let TreeKind::CaseDef(case) = raw.typed_ast.get(first).kind else {panic!()};
        let TreeKind::Block(body) = &raw.typed_ast.get(case.body).kind else {panic!()};
        let TreeKind::DefDef(def) = &raw.source_ast.get(raw.members.iter().find_map(|m| match m {dotty_tasty_pickler::ClassMemberPicklePlan::Method{source_tree,..}=>Some(*source_tree),_=>None}).unwrap()).kind else {panic!()};
        let TreeKind::Apply(source_call) = &raw.source_ast.get(def.rhs.unwrap()).kind else {panic!()};
        let mut source_match = source_call.args[0];
        while let TreeKind::PhaseSpecific(UntypedNode::Parens(p)) = raw.source_ast.get(source_match).kind {source_match=p.inner;}
        let TreeKind::Match(sm) = &raw.source_ast.get(source_match).kind else {panic!()};
        let TreeKind::CaseDef(sc) = raw.source_ast.get(sm.cases[0]).kind else {panic!()};
        for removed in [source_call.args[0],source_match,sm.selector,sm.cases[0],sc.pattern,sc.body] {
            let missing=Missing(raw.typed_bindings,removed);
            let candidate=ClassStatePicklePlan{typed_bindings:&missing, source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));
            assert_eq!(before,raw.store.checkpoint());
        }
        for mutation in 0..8 {
            let mut ast=AstArena::<Typed>::new();for (_,node) in raw.typed_ast.iter(){ast.alloc(node.clone());}
            match mutation {
                0=>{let TreeKind::Match(m)=&mut ast.get_mut(argument).kind else {panic!()};m.cases[1]=first;},
                1=>{let TreeKind::Literal(l)=&mut ast.get_mut(case.pattern).kind else {panic!()};l.value=dotty::core::Constant::Boolean(false);},
                2=>ast.get_mut(case.pattern).ty=raw.definitions.int,
                3=>ast.get_mut(matched.selector).ty=raw.definitions.int,
                4=>ast.get_mut(argument).ty=raw.definitions.boolean,
                5=>ast.get_mut(first).ty=raw.definitions.boolean,
                6=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(first).kind else {panic!()};c.guard=Some(matched.selector);},
                7=>{let TreeKind::Block(b)=&mut ast.get_mut(case.body).kind else {panic!()};b.expr=argument;},
                _=>unreachable!(),
            }
            let candidate=ClassStatePicklePlan{typed_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
            match mutation {
                0|7=>assert!(matches!(error,PickleError::RepeatedExpression{..}),"{mutation}: {error:?}"),
                2|4=>assert!(matches!(error,PickleError::BodyType{..}),"{mutation}: {error:?}"),
                _=>assert!(matches!(error,PickleError::Unsupported{..}),"{mutation}: {error:?}"),
            }
            assert_eq!(before,raw.store.checkpoint());
        }
        let mut ast=AstArena::<Untyped>::new();for (_,node) in raw.source_ast.iter(){ast.alloc(node.clone());}
        let TreeKind::Match(m)=&mut ast.get_mut(source_match).kind else {panic!()};m.cases.swap(0,1);
        let candidate=ClassStatePicklePlan{source_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
        assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::Unsupported{..})));
        for projection in [ProjectionLimits{max_expression_depth:0,..Default::default()},ProjectionLimits{max_items:0,..Default::default()}] {
            assert!(matches!(checked.pickle_with_limits(PickleLimits{projection,..Default::default()}),Err(PickleError::LimitExceeded{limit:0,..})));
            assert_eq!(before,raw.store.checkpoint());
        }
        assert_ne!(body.expr,argument);
        checked.pickle().unwrap();
    }).unwrap();
}

#[test]
fn boolean_match_bytecode_temporary_slots_branches_frames_and_bounds_are_exact() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_jvm_tasty_contract::*;
    let mut corruptions = 0;
    for (ty, descriptor, width) in TYPES {
        for expression in [SIMPLE, &forms(ty)[3]] {
            for injected in [false, true] {
                for style in 0..6 {
                    let text = source(ty, expression, injected, style);
                    let output = emit(&text);
                    let artifacts = super::binary_sibling_calls::owned_artifacts(&output);
                    let bytes = &artifacts.classfiles[1].classfile_bytes;
                    let file = ClassFile::decode(&mut Reader::new(bytes)).unwrap();
                    let method = file
                        .methods
                        .iter()
                        .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
                        .unwrap();
                    let expected = if injected {
                        format!("(JD{descriptor}){descriptor}")
                    } else {
                        format!("({descriptor}Lexample/Target;){descriptor}")
                    };
                    assert_eq!(
                        file.constant_pool.utf8(method.descriptor_index).unwrap(),
                        expected
                    );
                    let [Attribute::Code(code)] = method.attributes.as_slice() else {
                        panic!()
                    };
                    assert_eq!(
                        code.max_stack,
                        [3, 3.max(1 + 2 * width), 3 + width, 3 + width, 5, 3 + width][style]
                    );
                    let base = if injected { 5 + width } else { 2 + width };
                    assert_eq!(
                        code.max_locals,
                        base + if expression == SIMPLE { 1 } else { 2 }
                    );
                    assert!(code.exception_table.is_empty());
                    let start = (if injected { 4 } else { 1 })
                        + match style {
                            2 => 4,
                            4 => 3,
                            _ => 0,
                        };
                    assert_eq!(&code.code[start..start + 2], &[0x2a, 0xb4]);
                    let store = start + 4;
                    if base <= 3 {
                        assert_eq!(code.code[store], 0x3b + base as u8);
                        assert_eq!(code.code[store + 1], 0x1a + base as u8);
                    } else {
                        assert_eq!(
                            &code.code[store..store + 4],
                            &[0x36, base as u8, 0x15, base as u8]
                        );
                    }
                    let [Attribute::Other(frames)] = code.attributes.as_slice() else {
                        panic!()
                    };
                    assert_eq!(
                        file.constant_pool.utf8(frames.name_index),
                        Ok("StackMapTable")
                    );
                    assert_eq!(
                        u16::from_be_bytes(frames.bytes[..2].try_into().unwrap()),
                        (if expression == SIMPLE { 2 } else { 4 }) * if style == 3 { 2 } else { 1 }
                    );
                    let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                    let f = frames.bytes.as_ptr() as usize - bytes.as_ptr() as usize;
                    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
                        &text,
                        "MatchArguments.scala",
                        SOURCE_ID,
                        |batch| {
                            let plans: Vec<_> =
                                batch.classes.iter().map(|p| p.tasty_plan).collect();
                            let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                            let before = batch.jvm_unit.store.checkpoint();
                            for pos in
                                (offset..offset + code.code.len()).chain([offset - 7, offset - 5])
                            {
                                let mut bad = artifacts.clone();
                                bad.classfiles[1].classfile_bytes[pos] ^= 1;
                                assert!(
                                    matches!(
                                        validate_jvm_tasty_batch_artifacts(&proof, bad),
                                        Err(JvmTastyContractError::BatchArtifact {
                                            class_index: 1,
                                            phase: "cross-class invocation",
                                            ..
                                        })
                                    ),
                                    "{ty}/{expression}/{injected}/{style}/{pos}"
                                );
                                corruptions += 1;
                            }
                            for pos in [f + 1, f + 4, f + frames.bytes.len() - 1] {
                                let mut bad = artifacts.clone();
                                bad.classfiles[1].classfile_bytes[pos] ^= 1;
                                assert!(matches!(
                                    validate_jvm_tasty_batch_artifacts(&proof, bad),
                                    Err(JvmTastyContractError::BatchArtifact {
                                        class_index: 1,
                                        phase: "StackMapTable",
                                        ..
                                    })
                                ));
                                corruptions += 1;
                            }
                            assert_eq!(before, batch.jvm_unit.store.checkpoint());
                            validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
                        },
                    )
                    .unwrap();
                }
            }
        }
    }
    println!("Audited {corruptions} independent Boolean match argument corruptions");
    assert!(corruptions > 3000);
}

#[test]
fn boolean_match_arguments_preserve_call_results_determinism_and_explicit_exclusions() {
    for (ty, _, _) in TYPES {
        for (result, literal) in [
            ("Int", "1"),
            ("Boolean", "true"),
            ("Long", "7L"),
            ("Float", "-0.0f"),
            ("Double", "4.9e-324"),
            ("Unit", "()"),
        ] {
            for injected in [false, true] {
                let text = source(ty, SIMPLE, injected, 0)
                    .replacen(
                        &format!("): {ty} = b"),
                        &format!("): {result} = {literal}"),
                        1,
                    )
                    .replace(
                        &format!(
                            "): {ty} = {}.accept",
                            if injected { "inner" } else { "target" }
                        ),
                        &format!(
                            "): {result} = {}.accept",
                            if injected { "inner" } else { "target" }
                        ),
                    );
                emit(&text);
            }
        }
    }
    let text = source("Int", SIMPLE, false, 0);
    assert_eq!(emit(&text), emit(&text));
    let (target, reader) = text.split_once(";class Reader").unwrap();
    let reordered = format!(
        "package example;class Reader{reader};{}",
        target.strip_prefix("package example;").unwrap()
    )
    .replace("Target", "Provider")
    .replace("Reader", "Client")
    .replace("seed", "state")
    .replace("accept", "forwarded");
    assert_eq!(
        emit(&reordered).classes()[0].classfile_path(),
        "example/Client.class"
    );
    for expression in [
        "flag match {case true => x}",
        "flag match {case true => x;case true => x}",
        "flag match {case true if other => x;case false => this.seed}",
        "flag match {case true => x;case false if other => this.seed}",
        "flag match {case n @ true => x;case false => this.seed}",
        "flag match {case true | false => x}",
        "flag match {case true => x;case _ => this.seed}",
        "x match {case 0 => x;case _ => this.seed}",
        "flag match {case true => {val saved:Int=x;saved};case false => this.seed}",
        "flag match {case true => return x;case false => this.seed}",
        "flag match {case true => target.accept(x);case false => this.seed}",
    ] {
        assert!(
            dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &source("Int", expression, false, 0),
                "Bounds.scala",
                SOURCE_ID
            )
            .is_err(),
            "{expression}"
        );
    }
}

