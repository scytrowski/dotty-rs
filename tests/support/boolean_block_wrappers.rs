use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2545);
const SIMPLE: &str = "if ({flag && other}) x else this.seed";

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "BooleanBlockWrappers.scala",
        SOURCE_ID,
    )
    .unwrap_or_else(|error| panic!("{error:?}\n{text}"))
}

#[test]
fn boolean_block_wrappers_work_in_call_conditions() {
    for (ty, _, _) in super::if_call_arguments::TYPES {
        emit(&super::if_call_arguments::source(ty, SIMPLE, false, 0));
        // Move the previous sprint's exact source-only condition negative.
        emit(&super::if_call_arguments::source(
            ty,
            "{if ({flag && other}) x else this.seed}",
            false,
            0,
        ));
    }
}

#[test]
fn boolean_block_wrappers_keep_the_shared_typed_root_and_do_not_add_tasty_blocks() {
    use dotty::core::ast::TreeKind;
    use dotty_tasty::tasty::{APPLY_TAG, BLOCK_TAG, DEFDEF_TAG, RawTree, TastyFile};
    let text = super::if_call_arguments::source(
        "Int",
        "if ({{flag && other}}) x else this.seed",
        false,
        0,
    );
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
        &text,
        "BooleanBlockWrappers.scala",
        SOURCE_ID,
        |batch| {
            let raw = batch.classes[1].tasty_plan.plan();
            let root = batch.jvm_unit.classes[1].methods[0].body.unwrap();
            let TreeKind::Apply(call) = &raw.typed_ast.get(root).kind else {
                panic!()
            };
            let TreeKind::If(branch) = raw.typed_ast.get(call.args[0]).kind else {
                panic!()
            };
            assert!(matches!(
                raw.typed_ast.get(branch.cond).kind,
                TreeKind::Apply(_)
            ));
            let wrappers: Vec<_> = raw
                .source_ast
                .iter()
                .filter_map(|(id, node)| {
                    (matches!(node.kind, TreeKind::Block(_))
                        && raw.typed_bindings.typed_at(SOURCE_ID, id) == Some(branch.cond))
                    .then_some(id)
                })
                .collect();
            assert_eq!(wrappers.len(), 2);
            for id in wrappers {
                let TreeKind::Block(block) = &raw.source_ast.get(id).kind else {
                    panic!()
                };
                assert!(block.stats.is_empty());
                assert_eq!(
                    raw.typed_bindings.typed_at(SOURCE_ID, block.expr),
                    Some(branch.cond)
                );
            }
        },
    )
    .unwrap();
    let output = emit(&text);
    let control = emit(&super::if_call_arguments::source(
        "Int",
        "if (flag && other) x else this.seed",
        false,
        0,
    ));
    let f = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let c = TastyFile::parse_and_validate_scala_3_9(control.classes()[1].tasty_bytes()).unwrap();
    let index = f.ast_address_index().unwrap();
    assert_eq!(
        index.iter().filter(|n| n.tag == BLOCK_TAG).count(),
        c.ast_address_index()
            .unwrap()
            .iter()
            .filter(|n| n.tag == BLOCK_TAG)
            .count()
    );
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
    let RawTree::LengthNode(branch) = &app.arguments[0] else {
        panic!()
    };
    let branch = branch.decode_if().unwrap();
    let RawTree::LengthNode(condition) = branch.condition else {
        panic!()
    };
    assert_eq!(condition.tag, APPLY_TAG);
}

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}

#[test]
fn boolean_block_wrappers_preserve_complete_code_frames_bounds_and_expression_composition() {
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
        for condition in [
            "flag",
            "flag && other",
            "flag || !other",
            "!(flag ^ other)",
            "(flag:Boolean)",
            "if (flag) other else flag",
            "flag match {case true => other;case _ => flag}",
            "flag && 1 / zero > 0",
        ] {
            let expression = format!("if ({{{{{condition}}}}}) x else this.seed");
            let control = format!("if ({condition}) x else this.seed");
            for injected in [false, true] {
                for style in 0..6 {
                    let text = super::if_call_arguments::source(ty, &expression, injected, style);
                    let output = emit(&text);
                    assert_eq!(
                        code(&output),
                        code(&emit(&super::if_call_arguments::source(
                            ty, &control, injected, style
                        )))
                    );
                    let again = emit(&text);
                    for (a, b) in output.classes().iter().zip(again.classes()) {
                        assert_eq!(a.classfile_bytes(), b.classfile_bytes());
                        assert_eq!(a.tasty_bytes(), b.tasty_bytes());
                    }
                }
            }
        }
        for (selector, _, _) in super::if_call_arguments::TYPES {
            let expression = format!(
                "x match {{case _:{selector} if {{{{flag && other}}}} => this.seed;case _ => value}}"
            );
            let control = format!(
                "x match {{case _:{selector} if flag && other => this.seed;case _ => value}}"
            );
            for injected in [false, true] {
                for style in 0..6 {
                    assert_eq!(
                        code(&emit(&source(selector, ty, &expression, injected, style))),
                        code(&emit(&source(selector, ty, &control, injected, style)))
                    );
                }
            }
        }
        let text = super::if_call_arguments::source(ty, "if ({{flag}}) x else this.seed", false, 0)
            .replace(
                &format!("def accept(b: {ty}): {ty} = b"),
                &format!("def accept(b: {ty}): Unit = {{}}"),
            )
            .replace(&format!("target: Target): {ty}"), "target: Target): Unit");
        emit(&text);
    }
    for (expression, control) in [
        ("{{flag}} && {{other}}", "flag && other"),
        ("{{flag}} || {{other}}", "flag || other"),
        ("{{flag}} & {{other}}", "flag & other"),
        ("{{flag}} | {{other}}", "flag | other"),
        ("{{flag}} ^ {{other}}", "flag ^ other"),
        ("!{{flag}}", "!flag"),
    ] {
        for injected in [false, true] {
            for style in 0..6 {
                assert_eq!(
                    code(&emit(&super::if_call_arguments::source(
                        "Boolean", expression, injected, style
                    ))),
                    code(&emit(&super::if_call_arguments::source(
                        "Boolean", control, injected, style
                    )))
                );
            }
        }
    }
}

#[test]
fn boolean_block_wrappers_authenticate_every_alias_and_reject_malformed_plans_read_only() {
    use dotty::core::{
        SymbolId, TreeId,
        ast::{AstArena, TreeKind, Typed, Untyped},
    };
    use dotty_tasty_pickler::{ClassStatePicklePlan, LimitKind, PickleError, SourceTypedBindings};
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
        let text = super::if_call_arguments::source(
            ty,
            "if ({{flag && other}}) x else this.seed",
            true,
            0,
        );
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
            &text,
            "BooleanBlockWrappers.scala",
            SOURCE_ID,
            |batch| {
            let raw=batch.classes[1].tasty_plan.plan();let before=raw.store.checkpoint();
            let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};let TreeKind::If(branch)=raw.typed_ast.get(call.args[0]).kind else {panic!()};
            let aliases:Vec<_>=raw.source_ast.iter().filter_map(|(id,node)| (raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(branch.cond) && matches!(node.kind,TreeKind::Block(_)|TreeKind::PhaseSpecific(_))).then_some(id)).collect();
            assert!(aliases.len()>=3);
            for id in aliases {
                for replacement in [None,Some(root)] {
                    let changed=Changed(raw.typed_bindings,id,replacement);let candidate=ClassStatePicklePlan{typed_bindings:&changed,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                    assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual,..}) if tree==id && actual==replacement));assert_eq!(before,raw.store.checkpoint());
                }
            }
            let id=raw.source_ast.iter().find_map(|(id,node)|(raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(branch.cond) && matches!(node.kind,TreeKind::Block(_))).then_some(id)).unwrap();
            let alternate=raw.source_ast.iter().find_map(|(other,node)|(other!=id && raw.typed_bindings.typed_at(SOURCE_ID,other)==Some(branch.cond) && matches!(node.kind,TreeKind::Block(_))).then_some(other)).unwrap();
            for mutation in 0..3 {
                let mut ast=AstArena::<Untyped>::new();for (_,node) in raw.source_ast.iter(){ast.alloc(node.clone());}
                let TreeKind::Block(b)=&mut ast.get_mut(id).kind else {panic!()};match mutation {0=>b.stats.push(b.expr),1=>b.expr=id,2=>b.expr=alternate,_=>unreachable!()}
                let candidate=ClassStatePicklePlan{source_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                if mutation==2 {assert!(matches!(error,PickleError::LimitExceeded{kind:LimitKind::ExpressionDepth,..}));} else {assert!(matches!(error,PickleError::Unsupported{..}));}assert_eq!(before,raw.store.checkpoint());
            }
            let mut ast=AstArena::<Untyped>::new();for (_,node) in raw.source_ast.iter(){ast.alloc(node.clone());}
            let foreign=SourceId::from_index(2546);let span=ast.get(id).position.unwrap().span();ast.get_mut(id).position=Some(dotty::core::SourceSpan::new(foreign,span));
            let candidate=ClassStatePicklePlan{source_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::SourceSpan{expected,actual}) if expected==SOURCE_ID && actual==foreign));assert_eq!(before,raw.store.checkpoint());
            batch.classes[1].tasty_plan.pickle().unwrap();
        },
    ).unwrap();
        for condition in [
            "{0;flag}",
            "{val local=flag;local}",
            "{flag=false;flag}",
            "{return flag}",
            "{}",
            "{target}",
        ] {
            let expression = format!("if ({condition}) x else this.seed");
            assert!(
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &super::if_call_arguments::source(ty, &expression, false, 0),
                    "Bounds.scala",
                    SOURCE_ID
                )
                .is_err(),
                "{ty}/{condition}"
            );
        }
    }
}

#[test]
fn boolean_block_wrappers_work_in_ordinary_if_loop_and_match_guard_conditions() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    let emit = |text: &str| {
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_class(
            text,
            "BooleanBlockWrappers.scala",
            SOURCE_ID,
        )
        .unwrap_or_else(|error| panic!("{error:?}\n{text}"))
    };
    let code = |output: &dotty::jvm_tasty_artifacts::PairedJvmTastyArtifacts| {
        let f = ClassFile::decode(&mut Reader::new(output.classfile_bytes())).unwrap();
        let m = f
            .methods
            .iter()
            .find(|m| f.constant_pool.utf8(m.name_index) == Ok("f"))
            .unwrap();
        let [Attribute::Code(c)] = m.attributes.as_slice() else {
            panic!()
        };
        let attrs: Vec<_> = c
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
        (c.max_stack, c.max_locals, c.code.to_vec(), attrs)
    };
    for (wrapped, control) in [
        ("if ({{x && y}}) 1 else 2", "if (x && y) 1 else 2"),
        (
            "{var flag=x;var count=0;while ({{flag}}) do {count=count+1;flag=false};count}",
            "{var flag=x;var count=0;while flag do {count=count+1;flag=false};count}",
        ),
        (
            "x match {case true if {{y}} => 1;case _ => 2}",
            "x match {case true if y => 1;case _ => 2}",
        ),
    ] {
        let source = |body: &str| {
            format!("package example;class Reader {{def f(x:Boolean,y:Boolean):Int={body}}}")
        };
        assert_eq!(code(&emit(&source(wrapped))), code(&emit(&source(control))));
    }
}

fn fixture_source() -> String {
    let source = super::single_wildcard_call_arguments::fixture_source();
    let mut guards = 0;
    let mut parts = source.split("case ");
    let mut guarded = parts.next().unwrap().to_owned();
    for part in parts {
        guarded.push_str("case ");
        if let (Some(guard), Some(arrow)) = (part.find(" if "), part.find(" =>"))
            && guard < arrow
        {
            guarded.push_str(&part[..guard + 4]);
            guarded.push_str("{{");
            guarded.push_str(&part[guard + 4..arrow]);
            guarded.push_str("}}");
            guarded.push_str(&part[arrow..]);
            guards += 1;
            continue;
        }
        guarded.push_str(part);
    }
    let mut result = String::new();
    let mut remaining = guarded.as_str();
    let mut conditions = 0;
    while let Some(start) = remaining.find("if (") {
        let first = start + 4;
        let mut depth = 1;
        let mut end = None;
        for (offset, c) in remaining[first..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                end = Some(first + offset);
                break;
            }
        }
        let end = end.unwrap();
        result.push_str(&remaining[..first]);
        result.push_str("{{");
        result.push_str(&remaining[first..end]);
        result.push_str("}}");
        remaining = &remaining[end..];
        conditions += 1;
    }
    result.push_str(remaining);
    assert_eq!((guards, conditions), (76, 10));
    result
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = emit(&fixture_source());
    let directory = std::env::temp_dir().join(format!(
        "dotty-boolean-block-wrappers-{label}-{}",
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
fn boolean_block_wrappers_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    super::guarded_typed_match_arguments::execute_fixture_on_jdk21(write_fixture("java"));
}

#[test]
fn boolean_block_wrappers_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_boolean_block_wrappers/run.py"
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
        "Original Rust Boolean-block wrapper primitive argument calls accepted by pinned Scala 3.9"
    ));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
