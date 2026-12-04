use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2539);
const SIMPLE: &str = "x match {case _ => value}";

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}
fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "SingleWildcardArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn single_wildcard_arguments_preserve_original_ident_pattern_and_single_case() {
    use dotty_tasty::tasty::{CASEDEF_TAG, IDENT_TAG, RawTree, TastyFile};
    for (selector, _, _) in super::if_call_arguments::TYPES {
        // This exact expression replaces the identical negative in three older tables.
        let text = source(selector, "Int", SIMPLE, false, 0);
        emit(
            &text
                .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
                .replace(",target: Target", ""),
        );
        let output = emit(&text);
        let file =
            TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
        let index = file.ast_address_index().unwrap();
        let cases: Vec<_> = index
            .iter()
            .filter(|n| n.tag == CASEDEF_TAG)
            .map(|n| n.decode_case_def().unwrap())
            .collect();
        assert_eq!(cases.len(), 1);
        assert!(cases[0].guard.is_none());
        let RawTree::NatAst { tag, value, .. } = &cases[0].pattern else {
            panic!()
        };
        assert_eq!(*tag, IDENT_TAG);
        assert_eq!(file.render_name(*value).unwrap(), "_");
    }
    // Existing ascription, If and bitwise composition now admits the same match.
    for expression in [
        "((x match {case _=>x}):Int)",
        "if (flag) (x match {case _=>x}) else this.seed",
    ] {
        emit(&super::if_call_arguments::source(
            "Int", expression, false, 0,
        ));
    }
    emit(&super::int_mask_call_arguments::source(
        "Int",
        "(x match {case _=>x}) & 255",
        false,
        0,
    ));
}

#[test]
fn single_wildcard_arguments_compose_across_selectors_results_receivers_and_slots() {
    for (selector, _, _) in super::if_call_arguments::TYPES {
        for (ty, _, _) in super::if_call_arguments::TYPES {
            for expression in [
                SIMPLE.to_owned(),
                format!("(x:{selector}) match {{case _ => if (flag) this.seed else value}}"),
                "(x match {case _ => x}) match {case _ => (x match {case _ => value})}".to_owned(),
                format!("(if (other) ({SIMPLE}) else value):{ty}"),
            ] {
                for injected in [false, true] {
                    for style in 0..6 {
                        let text = source(selector, ty, &expression, injected, style);
                        let first = emit(&text);
                        let again = emit(&text);
                        // Erasing an already-proved type on an irrefutable pattern
                        // preserves code and all child-control-flow frames.
                        let control =
                            emit(&text.replace("case _ =>", &format!("case _:{selector} =>")));
                        let code =
                            |output: &dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts| {
                                use dotty::classfile::{Attribute, ClassFile, Reader};
                                let f = ClassFile::decode(&mut Reader::new(
                                    output.classes()[1].classfile_bytes(),
                                ))
                                .unwrap();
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
                                (c.max_stack, c.max_locals, c.code.to_vec(), frames)
                            };
                        assert_eq!(code(&first), code(&control));
                        for (a, b) in first.classes().iter().zip(again.classes()) {
                            assert_eq!(a.classfile_bytes(), b.classfile_bytes());
                            assert_eq!(a.tasty_bytes(), b.tasty_bytes());
                        }
                    }
                }
            }
            let text = source(selector, ty, SIMPLE, false, 0)
                .replace(
                    &format!("def accept(b: {ty}): {ty} = b"),
                    &format!("def accept(b: {ty}): Unit = {{}}"),
                )
                .replace(&format!("target: Target): {ty}"), "target: Target): Unit");
            emit(&text);
            if selector == "Int" {
                emit(&source(
                    selector,
                    ty,
                    "(1 / x) match {case _ => value}",
                    false,
                    0,
                ));
            }
            if selector == "Boolean" {
                emit(&source(
                    selector,
                    ty,
                    "(flag && other) match {case _ => value}",
                    false,
                    0,
                ));
            }
        }
    }
}

#[test]
fn single_wildcard_arguments_have_exact_selector_stores_bounds_and_no_match_tests_or_frames() {
    super::typed_match_fallbacks::authenticate_single_case_code(
        |_| SIMPLE.to_owned(),
        SOURCE_ID,
        "SingleWildcardArguments.scala",
    );
}

#[test]
fn single_wildcard_arguments_authenticate_bindings_types_limits_and_exclusions() {
    use dotty::core::{
        SymbolId, TreeId,
        ast::{AstArena, TreeKind, Typed, Untyped},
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
    for (selector, _, _) in super::if_call_arguments::TYPES {
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&source(selector,"Int",SIMPLE,true,0),"SingleWildcardArguments.scala",SOURCE_ID,|batch| {
            let checked=batch.classes[1].tasty_plan;let raw=checked.plan();let before=raw.store.checkpoint();
            let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};let argument=call.args[0];
            let TreeKind::Match(matched)=&raw.typed_ast.get(argument).kind else {panic!()};let case_id=matched.cases[0];let TreeKind::CaseDef(case)=raw.typed_ast.get(case_id).kind else {panic!()};
            let TreeKind::Block(body)=&raw.typed_ast.get(case.body).kind else {panic!()};
            for target in [argument,matched.selector,case_id,case.pattern,body.expr] {
                let removed=raw.source_ast.iter().find_map(|(id,_)|(raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(target)).then_some(id)).unwrap();let missing=Missing(raw.typed_bindings,removed);
                let candidate=ClassStatePicklePlan{typed_bindings:&missing,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));assert_eq!(before,raw.store.checkpoint());
            }
            for mutation in 0..8 {
                let mut ast=AstArena::<Typed>::new();for (_,node) in raw.typed_ast.iter(){ast.alloc(node.clone());}
                match mutation {
                    0=>ast.get_mut(case.pattern).ty=raw.definitions.unit,
                    1=>ast.get_mut(case.pattern).ty=if selector=="Long"{raw.definitions.int}else{raw.definitions.long},
                    2=>{let TreeKind::Ident(i)=&mut ast.get_mut(case.pattern).kind else {panic!()};i.backquoted=true;},
                    3=>{let TreeKind::Ident(i)=&mut ast.get_mut(case.pattern).kind else {panic!()};let TreeKind::Ident(v)=raw.typed_ast.get(body.expr).kind else {panic!()};i.name=v.name;},
                    4=>ast.get_mut(matched.selector).ty=raw.definitions.unit,
                    5=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(case_id).kind else {panic!()};c.guard=Some(argument);},
                    6=>{let TreeKind::Block(b)=&mut ast.get_mut(case.body).kind else {panic!()};b.expr=argument;},
                    7=>{let TreeKind::Match(m)=&mut ast.get_mut(argument).kind else {panic!()};m.cases.push(case_id);},
                    _=>unreachable!(),
                }
                let candidate=ClassStatePicklePlan{typed_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                match mutation {
                    0|1|4=>assert!(matches!(error,PickleError::BodyType{..}),"{mutation}: {error:?}"),
                    6=>assert!(matches!(error,PickleError::RepeatedExpression{..}),"{mutation}: {error:?}"),
                    _=>assert!(matches!(error,PickleError::Unsupported{..}),"{mutation}: {error:?}"),
                }
                assert_eq!(before,raw.store.checkpoint());
            }
            for projection in [ProjectionLimits{max_items:1,..Default::default()},ProjectionLimits{max_expression_depth:1,..Default::default()}] {
                assert!(matches!(checked.pickle_with_limits(PickleLimits{projection,..Default::default()}),Err(PickleError::LimitExceeded{..})));assert_eq!(before,raw.store.checkpoint());
            }
            checked.pickle().unwrap();
        }).unwrap();
        for expression in [
            "x match {case _ if true => value}",
            "x match {case _ => value;case _ => this.seed}",
            "x match {case n => value}",
            "x match {case (_) => value}",
            "x match {case _ | _ => value}",
        ] {
            assert!(
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &source(selector, "Int", expression, false, 0),
                    "Bounds.scala",
                    SOURCE_ID
                )
                .is_err(),
                "{expression}"
            );
        }
    }
}

// Derive thirteen methods from the frozen source, with unchanged client expectations.
fn fixture_source() -> String {
    let mut holder = false;
    let mut changed = 0;
    let lines =
        include_str!("../fixtures/jvm_tasty_guarded_typed_matches/GuardedTypedMatches.scala")
            .lines()
            .map(|line| {
                if line.starts_with("class Holder(") {
                    holder = true;
                }
                if line.contains("def sole") || line.contains("def selectorTrap(") {
                    changed += 1;
                    let mut result = line.to_owned();
                    for family in ["Int", "Boolean", "Long", "Float", "Double"] {
                        result = result.replace(&format!("case _:{family} =>"), "case _ =>");
                    }
                    result
                } else if holder && line.contains("def call") {
                    changed += 1;
                    let start = line.find("(wideKey match").unwrap();
                    let end = line.rfind(')').unwrap();
                    let operand = &line[start..end];
                    format!(
                        "{}(wideKey match {{case _ => {operand}}}){}",
                        &line[..start],
                        &line[end..]
                    )
                } else if line.contains("def putInt(") {
                    changed += 1;
                    line.replace("(wideKey match {", "(key match {case _ => (wideKey match {")
                        .replace("}),x)", "})}),x)")
                } else if line.contains("def mixed(") {
                    changed += 1;
                    line.replacen("(x match {", "(x match {case _ => (x match {", 1)
                        .replace("}),0)", "})}),0)")
                } else {
                    line.to_owned()
                }
            })
            .collect::<Vec<_>>();
    assert_eq!(changed, 13);
    let source = lines.join("\n") + "\n";
    assert_eq!(source.matches("case _ =>").count(), 13);
    source
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = emit(&fixture_source());
    let directory = std::env::temp_dir().join(format!(
        "dotty-single-wildcard-arguments-{label}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("example")).unwrap();
    for pair in output.classes() {
        std::fs::write(
            directory.join(pair.classfile_path()),
            pair.classfile_bytes(),
        )
        .unwrap();
        std::fs::write(directory.join(pair.tasty_path()), pair.tasty_bytes()).unwrap();
    }
    directory
}

#[test]
fn single_wildcard_arguments_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    super::guarded_typed_match_arguments::execute_fixture_on_jdk21(write_fixture("java"));
}

#[test]
fn single_wildcard_arguments_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_single_wildcard_arguments/run.py"
        ))
        .arg(&directory)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8(run.stdout).unwrap();
    assert!(stdout.contains(
        "Original Rust single-wildcard match primitive argument calls accepted by pinned Scala 3.9"
    ));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
