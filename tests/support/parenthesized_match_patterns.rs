use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2541);
const SIMPLE: &str = "x match {case (0) => this.seed;case (_) => value}";

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "ParenthesizedMatchPatterns.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn parenthesized_patterns_work_in_standalone_and_call_argument_matches() {
    let text = source("Int", "Int", SIMPLE, false, 0);
    emit(
        &text
            .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
            .replace(",target: Target", ""),
    );
    emit(&text);
    // Move the historical negative examples verbatim into positive coverage.
    emit(&source(
        "Int",
        "Int",
        "x match {case (0) => this.seed;case _ => value}",
        false,
        0,
    ));
    for (selector, _, _) in super::if_call_arguments::TYPES {
        emit(&source(
            selector,
            "Int",
            "x match {case (_) => value}",
            false,
            0,
        ));
    }
    for (selector, expression) in [
        ("Long", "x match {case (1L) => this.seed;case _ => value}"),
        (
            "Float",
            "x match {case (1.0f) => this.seed;case _ => value}",
        ),
        (
            "Double",
            "x match {case (1.0d) => this.seed;case _ => value}",
        ),
    ] {
        emit(&source(selector, "Int", expression, false, 0));
    }
}

// Wrap source patterns only; the canonical typed nodes must stay identical.
fn parenthesize(text: &str, levels: usize) -> String {
    let mut cases = text.split("case ");
    let mut result = cases.next().unwrap().to_owned();
    for case in cases {
        let end = case
            .find(" if ")
            .into_iter()
            .chain(case.find(" =>"))
            .min()
            .unwrap();
        result.push_str(&format!(
            "case {}{}{}{}",
            "(".repeat(levels),
            case[..end].trim(),
            ")".repeat(levels),
            &case[end..]
        ));
    }
    result
}

fn literal(selector: &str) -> &str {
    match selector {
        "Int" => "65536",
        "Boolean" => "true",
        "Long" => "-9223372036854775808L",
        "Float" => "-0.0f",
        "Double" => "-0.0d",
        _ => unreachable!(),
    }
}

#[test]
fn parenthesized_patterns_preserve_literal_bits_and_plain_ident_in_tasty() {
    use dotty_tasty::tasty::{
        CASEDEF_TAG, DOUBLECONST_TAG, FLOATCONST_TAG, IDENT_TAG, INTCONST_TAG, LONGCONST_TAG,
        RawTree, TRUECONST_TAG, TastyFile, TermValue,
    };
    for (selector, tag, value) in [
        ("Int", INTCONST_TAG, Some(TermValue::Int(65536))),
        ("Boolean", TRUECONST_TAG, None),
        ("Long", LONGCONST_TAG, Some(TermValue::LongInt(i64::MIN))),
        ("Float", FLOATCONST_TAG, Some(TermValue::Int(i32::MIN))),
        (
            "Double",
            DOUBLECONST_TAG,
            Some(TermValue::LongInt(i64::MIN)),
        ),
    ] {
        let expression = format!(
            "x match {{case {} if flag => this.seed;case _ => value}}",
            literal(selector)
        );
        let output = emit(&source(
            selector,
            "Int",
            &parenthesize(&expression, 2),
            false,
            0,
        ));
        let file =
            TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
        let index = file.ast_address_index().unwrap();
        let cases: Vec<_> = index
            .iter()
            .filter(|n| n.tag == CASEDEF_TAG)
            .map(|n| n.decode_case_def().unwrap())
            .collect();
        assert_eq!(cases.len(), 2);
        assert!(cases[0].guard.is_some());
        assert!(cases[1].guard.is_none());
        let RawTree::Leaf(leaf) = &cases[0].pattern else {
            panic!()
        };
        assert_eq!(leaf.tag, tag);
        if let Some(value) = value {
            assert_eq!(leaf.value, value);
        }
        let RawTree::NatAst { tag, value, .. } = &cases[1].pattern else {
            panic!()
        };
        assert_eq!(*tag, IDENT_TAG);
        assert_eq!(file.render_name(*value).unwrap(), "_");
    }
}

#[test]
fn parenthesized_patterns_preserve_code_frames_bounds_and_composition() {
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
    for (selector, _, _) in super::if_call_arguments::TYPES {
        for (ty, _, _) in super::if_call_arguments::TYPES {
            let single = "x match {case _ => value}";
            let simple = format!(
                "x match {{case {} if flag => this.seed;case _ if other => value;case _ => value}}",
                literal(selector)
            );
            for expression in [
                single.to_owned(),
                simple.clone(),
                format!("(if (other) ({simple}) else value):{ty}"),
                format!(
                    "(x match {{case _ => x}}) match {{case {} | {} if (x match {{case _ => flag}}) => ({simple});case _:{selector} => value}}",
                    literal(selector),
                    literal(selector)
                ),
            ] {
                for injected in [false, true] {
                    for style in 0..6 {
                        let text = source(selector, ty, &expression, injected, style);
                        let output = emit(&parenthesize(&text, 2));
                        assert_eq!(code(&output), code(&emit(&text)));
                        let again = emit(&parenthesize(&text, 2));
                        for (a, b) in output.classes().iter().zip(again.classes()) {
                            assert_eq!(a.classfile_bytes(), b.classfile_bytes());
                            assert_eq!(a.tasty_bytes(), b.tasty_bytes());
                        }
                    }
                }
            }
            let text = source(selector, ty, single, false, 0)
                .replace(
                    &format!("def accept(b: {ty}): {ty} = b"),
                    &format!("def accept(b: {ty}): Unit = {{}}"),
                )
                .replace(&format!("target: Target): {ty}"), "target: Target): Unit");
            emit(&parenthesize(&text, 2));
        }
        // Typed/alternative wrappers were already accepted; retain that surface.
        for expression in [
            format!(
                "x match {{case _:{selector} if flag => this.seed;case _:{selector} => value}}"
            ),
            format!(
                "x match {{case ({0}) | ({0}) => this.seed;case _ => value}}",
                literal(selector)
            ),
        ] {
            emit(&source(
                selector,
                "Int",
                &parenthesize(&expression, 2),
                false,
                0,
            ));
        }
    }
    for expression in [
        "x match {case true => this.seed;case false => value}",
        "x match {case true | false => value}",
        "x match {case true if flag => this.seed;case false | true => value}",
    ] {
        emit(&source(
            "Boolean",
            "Int",
            &parenthesize(expression, 2),
            false,
            0,
        ));
    }
}

#[test]
fn parenthesized_wildcards_retain_exact_selector_stores_and_read_only_code_rejection() {
    super::typed_match_fallbacks::authenticate_single_case_code(
        |_| "x match {case ((_)) => value}".to_owned(),
        SOURCE_ID,
        "ParenthesizedMatchPatterns.scala",
    );
}

#[test]
fn parenthesized_patterns_authenticate_every_wrapper_binding_and_bound_cycles() {
    use dotty::core::{
        SymbolId, TreeId,
        ast::{AstArena, TreeKind, Typed, Untyped, UntypedNode},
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
    for (selector, _, _) in super::if_call_arguments::TYPES {
        let expression = format!(
            "x match {{case {} if flag => this.seed;case _ => value}}",
            literal(selector)
        );
        let text = source(selector, "Int", &parenthesize(&expression, 2), true, 0);
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
            &text,
            "ParenthesizedMatchPatterns.scala",
            SOURCE_ID,
            |batch| {
            let checked=batch.classes[1].tasty_plan;let raw=checked.plan();let before=raw.store.checkpoint();
            let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();
            let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};let argument=call.args[0];
            let TreeKind::Match(matched)=&raw.typed_ast.get(argument).kind else {panic!()};
            let source_match=raw.source_ast.iter().find_map(|(id,node)| {
                if raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(argument)
                    && let TreeKind::Match(m)=&node.kind {return Some(m.clone());}
                None
            }).unwrap();
            for source_case in source_match.cases {
                let TreeKind::CaseDef(case)=raw.source_ast.get(source_case).kind else {panic!()};
                let mut id=case.pattern;
                for level in 0..3 {
                    for replacement in [None,Some(argument)] {
                        let changed=Changed(raw.typed_bindings,id,replacement);
                        let candidate=ClassStatePicklePlan{typed_bindings:&changed,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                        assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual,..}) if tree==id && actual==replacement));
                        assert_eq!(before,raw.store.checkpoint());
                    }
                    if level<2 {
                        let TreeKind::PhaseSpecific(UntypedNode::Parens(p))=&raw.source_ast.get(id).kind else {panic!()};id=p.inner;
                    }
                }
                let mut ast=AstArena::<Untyped>::new();for (_,node) in raw.source_ast.iter(){ast.alloc(node.clone());}
                let TreeKind::PhaseSpecific(UntypedNode::Parens(p))=&mut ast.get_mut(case.pattern).kind else {panic!()};p.inner=case.pattern;
                let candidate=ClassStatePicklePlan{source_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::LimitExceeded{..})));
                assert_eq!(before,raw.store.checkpoint());
            }
            for &case in &matched.cases {
                let TreeKind::CaseDef(case)=raw.typed_ast.get(case).kind else {panic!()};
                let mut ast=AstArena::<Typed>::new();for (_,node) in raw.typed_ast.iter(){ast.alloc(node.clone());}
                ast.get_mut(case.pattern).ty=raw.definitions.unit;
                let candidate=ClassStatePicklePlan{typed_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyType{tree,..}) if tree==case.pattern));
                assert_eq!(before,raw.store.checkpoint());
            }
            for projection in [ProjectionLimits{max_items:1,..Default::default()},ProjectionLimits{max_expression_depth:1,..Default::default()}] {
                assert!(matches!(checked.pickle_with_limits(PickleLimits{projection,..Default::default()}),Err(PickleError::LimitExceeded{..})));assert_eq!(before,raw.store.checkpoint());
            }
            checked.pickle().unwrap();
        }).unwrap();
        for expression in [
            "x match {case _ if true => value}",
            "x match {case _ => this.seed;case _ => value}",
            "x match {case n => value}",
            "x match {case _ | _ => value}",
            "x match {case _ if ({val saved:Boolean=flag;saved}) => this.seed;case _ => value}",
        ] {
            assert!(
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &source(selector, "Int", &parenthesize(expression, 2), false, 0),
                    "Bounds.scala",
                    SOURCE_ID
                )
                .is_err(),
                "{expression}"
            );
        }
    }
}

fn fixture_source() -> String {
    let source = super::single_wildcard_call_arguments::fixture_source();
    let wrapped = parenthesize(&source, 2);
    assert_eq!(wrapped.matches("case ").count(), 133);
    assert_eq!(wrapped.matches("case ((_))").count(), 13);
    wrapped
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = emit(&fixture_source());
    let directory = std::env::temp_dir().join(format!(
        "dotty-parenthesized-match-patterns-{label}-{}",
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
fn parenthesized_patterns_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    super::guarded_typed_match_arguments::execute_fixture_on_jdk21(write_fixture("java"));
}

#[test]
fn parenthesized_patterns_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_parenthesized_match_patterns/run.py"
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
        "Original Rust parenthesized-pattern primitive argument calls accepted by pinned Scala 3.9"
    ));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
