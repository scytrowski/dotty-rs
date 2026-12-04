use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2536);

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "GuardedWildcardMatches.scala",
        SOURCE_ID,
    )
    .unwrap()
}

const SIMPLE: &str =
    "x match {case _ if flag => this.seed;case _ if other => value;case _ => this.seed}";

#[test]
fn guarded_wildcard_match_arguments_preserve_patterns_guards_and_order() {
    use dotty_tasty::tasty::{CASEDEF_TAG, IDENT_TAG, RawTree, TastyFile};
    for (selector, _, _) in super::if_call_arguments::TYPES {
        let text = source(selector, "Int", SIMPLE, false, 0);
        emit(
            &text
                .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
                .replace(",target: Target", ""),
        );
        // This exact expression was a guarded-typed sprint rejection.
        emit(&source(
            selector,
            "Int",
            "x match {case _ if flag => this.seed;case _ => value}",
            false,
            0,
        ));
        let output = emit(&text);
        let file =
            TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
        let index = file.ast_address_index().unwrap();
        let cases: Vec<_> = index
            .iter()
            .filter(|n| n.tag == CASEDEF_TAG)
            .map(|n| n.decode_case_def().unwrap())
            .collect();
        assert_eq!(
            cases.iter().map(|c| c.guard.is_some()).collect::<Vec<_>>(),
            [true, true, false]
        );
        for case in cases {
            let RawTree::NatAst { tag, value, .. } = case.pattern else {
                panic!()
            };
            assert_eq!(tag, IDENT_TAG);
            assert_eq!(file.render_name(value).unwrap(), "_");
        }
    }
}

#[test]
fn guarded_wildcard_match_arguments_compose_across_categories_receivers_and_slots() {
    for (selector, literal) in [
        ("Int", "0"),
        ("Boolean", "true"),
        ("Long", "0L"),
        ("Float", "-0.0f"),
        ("Double", "-0.0d"),
    ] {
        for (ty, _, _) in super::if_call_arguments::TYPES {
            for expression in [
                SIMPLE.to_owned(),
                format!(
                    "x match {{case {literal} if flag => value;case _ if other => this.seed;case _:{selector} if flag => value;case _:{selector} => this.seed}}"
                ),
                format!(
                    "(x:{selector}) match {{case _ if (x match {{case _ if other => flag;case _ => other}}) => (if (flag) this.seed else value);case _ => value}}"
                ),
            ] {
                for injected in [false, true] {
                    for style in 0..6 {
                        let text = source(selector, ty, &expression, injected, style);
                        let output = emit(&text);
                        let again = emit(&text);
                        for (a, b) in output.classes().iter().zip(again.classes()) {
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
        }
    }
    emit(&source(
        "Boolean",
        "Int",
        "x match {case _ if flag => this.seed;case true => value;case false => this.seed}",
        false,
        0,
    ));
}

#[test]
fn guarded_wildcard_match_arguments_authenticate_exact_edges_frames_and_bounds() {
    super::guarded_typed_match_arguments::authenticate_guard_only_matches(
        |_| SIMPLE.to_owned(),
        SOURCE_ID,
        "GuardedWildcardMatches.scala",
    );
}

#[test]
fn guarded_wildcard_match_arguments_authenticate_bindings_types_guards_limits_and_exclusions() {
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
        let text = source(selector, "Int", SIMPLE, true, 0);
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&text,"GuardedWildcardMatches.scala",SOURCE_ID,|batch| {
            let checked=batch.classes[1].tasty_plan; let raw=checked.plan();let before=raw.store.checkpoint();
            let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};let argument=call.args[0];
            let TreeKind::Match(matched)=&raw.typed_ast.get(argument).kind else {panic!()};
            let cases:Vec<_>=matched.cases.iter().map(|&id| {let TreeKind::CaseDef(c)=raw.typed_ast.get(id).kind else {panic!()};c}).collect();
            for target in [matched.selector,cases[0].pattern,cases[0].guard.unwrap(),cases[1].pattern,cases[1].guard.unwrap(),cases[2].pattern] {
                let removed=raw.source_ast.iter().find_map(|(id,_)|(raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(target)).then_some(id)).unwrap();let missing=Missing(raw.typed_bindings,removed);
                let candidate=ClassStatePicklePlan{typed_bindings:&missing,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));assert_eq!(before,raw.store.checkpoint());
            }
            for mutation in 0..10 {
                let mut ast=AstArena::<Typed>::new();for (_,node) in raw.typed_ast.iter(){ast.alloc(node.clone());}
                match mutation {
                    0=>ast.get_mut(cases[0].pattern).ty=raw.definitions.unit,
                    1=>ast.get_mut(cases[1].pattern).ty=if selector=="Long" {raw.definitions.int} else {raw.definitions.long},
                    2=>{let TreeKind::Ident(i)=&mut ast.get_mut(cases[0].pattern).kind else {panic!()};i.backquoted=true;},
                    3=>{let TreeKind::Ident(i)=&mut ast.get_mut(cases[0].pattern).kind else {panic!()};let TreeKind::Ident(flag)=raw.typed_ast.get(cases[0].guard.unwrap()).kind else {panic!()};i.name=flag.name;},
                    4=>ast.get_mut(cases[0].guard.unwrap()).ty=raw.definitions.long,
                    5=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(matched.cases[0]).kind else {panic!()};c.guard=None;},
                    6=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(matched.cases[2]).kind else {panic!()};c.guard=cases[0].guard;},
                    7=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(matched.cases[0]).kind else {panic!()};c.guard=Some(argument);},
                    8=>{let TreeKind::Match(m)=&mut ast.get_mut(argument).kind else {panic!()};m.cases.swap(0,2);},
                    9=>ast.get_mut(matched.selector).ty=raw.definitions.unit,
                    _=>unreachable!(),
                }
                let candidate=ClassStatePicklePlan{typed_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                match mutation {
                    0|1|9=>assert!(matches!(error,PickleError::BodyType{..}),"{mutation}: {error:?}"),
                    7=>assert!(matches!(error,PickleError::RepeatedExpression{..}),"{mutation}: {error:?}"),
                    _=>assert!(matches!(error,PickleError::Unsupported{..}),"{mutation}: {error:?}"),
                }
                assert_eq!(before,raw.store.checkpoint());
            }
            for projection in [ProjectionLimits{max_items:1,..Default::default()},ProjectionLimits{max_expression_depth:1,..Default::default()}] {
                let result=checked.pickle_with_limits(PickleLimits{projection,..Default::default()});
                assert!(matches!(result,Err(PickleError::LimitExceeded{..})), "{projection:?}: {:?}", result.as_ref().err());assert_eq!(before,raw.store.checkpoint());
            }
            checked.pickle().unwrap();
        }).unwrap();
        for expression in [
            "x match {case _ if flag => this.seed}",
            "x match {case _ => this.seed;case _ => value}",
            "x match {case _ if flag => this.seed;case _ if other => value}",
            "x match {case _ => value}",
            "x match {case n if flag => this.seed;case _ => value}",
            "x match {case _ | _ if flag => this.seed;case _ => value}",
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

// Change only guarded typed wildcard prefixes in the frozen producer source.
// Typed final fallbacks and single typed matches remain as regression controls.
fn fixture_source() -> String {
    let mut source =
        include_str!("../fixtures/jvm_tasty_guarded_typed_matches/GuardedTypedMatches.scala")
            .to_owned();
    for (selector, _, _) in super::if_call_arguments::TYPES {
        source = source.replace(&format!("case _:{selector} if"), "case _ if");
    }
    assert!(!source.contains("case _:Float if"));
    assert_eq!(source.matches("case _ if").count(), 27);
    source
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let source = fixture_source();
    let output = emit(&source);
    let directory = std::env::temp_dir().join(format!(
        "dotty-guarded-wildcard-match-arguments-{label}-{}",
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
fn guarded_wildcard_match_arguments_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    super::guarded_typed_match_arguments::execute_fixture_on_jdk21(write_fixture("java"));
}

#[test]
fn guarded_wildcard_matches_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_guarded_wildcard_matches/run.py"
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
        "Original Rust guarded-wildcard match primitive argument calls accepted by pinned Scala 3.9"
    ));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
