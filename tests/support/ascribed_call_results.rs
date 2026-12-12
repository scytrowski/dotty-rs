use dotty::core::SourceId;
const SOURCE_ID: SourceId = SourceId::from_index(2553);
const RESULTS: [(&str, &str); 6] = [
    ("Int", "7"),
    ("Boolean", "true"),
    ("Long", "9000000000L"),
    ("Float", "-0.0f"),
    ("Double", "4.9e-324"),
    ("Unit", "()"),
];
fn source(ty: &str, literal: &str, arity: usize, injected: bool, wrappers: usize) -> String {
    let input = if ty == "Unit" { "Int" } else { ty };
    let (signature, args, value, primitive) = match arity {
        0 => (
            String::new(),
            String::new(),
            literal.to_owned(),
            String::new(),
        ),
        1 => (
            format!("a:{input}"),
            "x".into(),
            "a".into(),
            format!("x:{input}"),
        ),
        2 => (
            format!("a:{input},b:{input}"),
            "x,x".into(),
            "b".into(),
            format!("x:{input}"),
        ),
        _ => unreachable!(),
    };
    let value = if ty == "Unit" { "()" } else { &value };
    let (constructor, field, receiver) = if injected {
        (
            "(target:Target)",
            "private val inner:Target=target;",
            "inner",
        )
    } else {
        ("", "", "target")
    };
    let parameters = if injected {
        primitive
    } else if primitive.is_empty() {
        "target:Target".into()
    } else {
        format!("{primitive},target:Target")
    };
    let mut body = format!("{receiver}.accept({args})");
    for _ in 0..wrappers {
        body = format!("(({body}):{ty})");
    }
    format!(
        "package example;class Target {{def accept({signature}): {ty} = {value}}};class Reader{constructor} {{{field}def call({parameters}): {ty} = {body}}}"
    )
}
fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "AscribedCallResults.scala",
        SOURCE_ID,
    )
    .unwrap_or_else(|e| panic!("{e:?}\n{text}"))
}
#[test]
fn ascribed_results_complete_all_existing_sibling_call_arities_and_result_families() {
    for (ty, literal) in RESULTS {
        for arity in 0..=2 {
            for injected in [false, true] {
                emit(&source(ty, literal, arity, injected, 0));
                emit(&source(ty, literal, arity, injected, 2));
            }
        }
    }
}

fn assert_code_and_determinism(text: &str, control: &str) {
    let output = emit(text);
    assert_eq!(
        super::parenthesized_leaf_arguments::code(&output),
        super::parenthesized_leaf_arguments::code(&emit(control)),
        "{text}"
    );
    let again = emit(text);
    for (a, b) in output.classes().iter().zip(again.classes()) {
        assert_eq!(a.classfile_bytes(), b.classfile_bytes());
        assert_eq!(a.tasty_bytes(), b.tasty_bytes());
    }
}
fn wrap_last_call(text: &str, ty: &str) -> String {
    let start = text.rfind(" = ").unwrap() + 3;
    assert!(text.ends_with('}'));
    format!(
        "{}(({}):{ty})}}",
        &text[..start],
        &text[start..text.len() - 1]
    )
}
#[test]
fn ascribed_results_preserve_complete_code_frames_bounds_wire_nodes_and_determinism() {
    use dotty_tasty::tasty::{
        APPLY_TAG, DEFDEF_TAG, RawTree, RenderedSignedName, TYPED_TAG, TastyFile,
    };
    let mut cases = 0;
    for (ty, literal) in RESULTS {
        for arity in 0..=2 {
            for injected in [false, true] {
                for wrappers in [1, 2, 4] {
                    let text = source(ty, literal, arity, injected, wrappers);
                    assert_code_and_determinism(&text, &source(ty, literal, arity, injected, 0));
                    cases += 1;
                    let output = emit(&text);
                    let file =
                        TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes())
                            .unwrap();
                    let index = file.ast_address_index().unwrap();
                    let method = index
                        .iter()
                        .filter(|n| n.tag == DEFDEF_TAG)
                        .find(|n| {
                            file.render_name(n.decode_defdef_body().unwrap().name)
                                .unwrap()
                                == "call"
                        })
                        .unwrap()
                        .decode_defdef_body()
                        .unwrap();
                    let mut tree = method.rhs.unwrap();
                    for _ in 0..wrappers {
                        let RawTree::LengthNode(cast) = tree else {
                            panic!()
                        };
                        assert_eq!(cast.tag, TYPED_TAG);
                        tree = cast.decode_typed().unwrap().expression;
                    }
                    let RawTree::LengthNode(call) = tree else {
                        panic!()
                    };
                    assert_eq!(call.tag, APPLY_TAG);
                    let call = call.decode_apply().unwrap();
                    assert_eq!(call.arguments.len(), arity);
                    let signed: Vec<_> = index
                        .iter()
                        .filter_map(|n| n.decode_select_in().ok())
                        .filter_map(|n| file.names().render_signed_name(n.name).unwrap())
                        .collect();
                    assert!(signed.iter().any(|name|matches!(name,RenderedSignedName::Signed{original,signature}
            if original=="accept" && signature.result==format!("scala.{ty}") && signature.parameters.len()==arity)));
                }
            }
        }
    }
    for (ty, _, _) in super::if_call_arguments::TYPES {
        for value in [
            "if (flag) x else this.seed",
            "x match {case _ => this.seed}",
            &format!("({{{{x}}}}:{ty})"),
            &format!("((x:{ty}):{ty})"),
        ] {
            for injected in [false, true] {
                for style in 0..6 {
                    let control = super::if_call_arguments::source(ty, value, injected, style);
                    assert_code_and_determinism(&wrap_last_call(&control, ty), &control);
                    cases += 1;
                }
            }
        }
    }
    for (ty, literal) in RESULTS {
        let input = if ty == "Unit" { "Int" } else { ty };
        for injected in [false, true] {
            let change = |text: String| {
                text.replace(
                    &format!("x:{input}"),
                    &format!("left:{input},right:{input}"),
                )
                .replace("accept(x,x)", "accept(left,right)")
            };
            assert_code_and_determinism(
                &change(source(ty, literal, 2, injected, 2)),
                &change(source(ty, literal, 2, injected, 0)),
            );
            cases += 1;
        }
        let change = |text: String| {
            text.replace(
                "def call()",
                "def call(i:Int,b:Boolean,l:Long,f:Float,d:Double)",
            )
        };
        assert_code_and_determinism(
            &change(source(ty, literal, 0, true, 2)),
            &change(source(ty, literal, 0, true, 0)),
        );
        cases += 1;
    }
    for (ty, literal) in RESULTS
        .into_iter()
        .filter(|(ty, _)| !["Boolean", "Unit"].contains(ty))
    {
        for arity in 0..=2 {
            for injected in [false, true] {
                let control = source(ty, literal, arity, injected, 2);
                let receiver = if injected { "inner" } else { "target" };
                let args = match arity {
                    0 => "",
                    1 => "x",
                    _ => "x,x",
                };
                let call = format!("{receiver}.accept({args})");
                assert_code_and_determinism(
                    &control.replace(&call, &format!("{{{call}}}")),
                    &control,
                );
                cases += 1;
            }
        }
    }
    assert_eq!(cases, 390);
}

#[test]
fn ascribed_results_authenticate_source_bindings_types_limits_and_exclusions_read_only() {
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
        fn typed_at(&self, s: SourceId, t: TreeId<Untyped>) -> Option<TreeId<Typed>> {
            if t == self.1 {
                self.2
            } else {
                self.0.typed_at(s, t)
            }
        }
        fn planned_class_symbols(&self) -> &[SymbolId] {
            self.0.planned_class_symbols()
        }
        fn planned_method_symbols(&self) -> &[SymbolId] {
            self.0.planned_method_symbols()
        }
    }
    fn check(
        batch: dotty::jvm_tasty_plan::PairedJvmTastyBatchPlan<'_>,
        ty: &str,
        arity: usize,
        injected: bool,
    ) -> (usize, usize) {
        let mut bindings = 0;
        let mut source_spans = 0;
        let raw = batch.classes[1].tasty_plan.plan();
        let before = raw.store.checkpoint();
        let root = batch.jvm_unit.classes[1].methods[0].body.unwrap();
        let method_tree = raw
            .source_index
            .definition_of(batch.jvm_unit.classes[1].methods[0].method)
            .unwrap();
        let dotty::core::SourceDefinition::Canonical { tree, .. } = method_tree else {
            panic!()
        };
        let TreeKind::DefDef(def) = &raw.source_ast.get(tree).kind else {
            panic!()
        };
        let source_root = def.rhs.unwrap();
        let mut current = source_root;
        let mut nodes = Vec::new();
        let call = loop {
            nodes.push(current);
            match &raw.source_ast.get(current).kind {
                TreeKind::PhaseSpecific(UntypedNode::Parens(p)) => current = p.inner,
                TreeKind::Typed(c) => {
                    nodes.push(c.tpt);
                    current = c.expr;
                }
                TreeKind::Apply(c) => {
                    nodes.push(c.function);
                    let TreeKind::Select(s) = raw.source_ast.get(c.function).kind else {
                        panic!()
                    };
                    nodes.push(s.qualifier);
                    nodes.extend(c.args.iter().copied());
                    break raw.typed_bindings.typed_at(SOURCE_ID, current).unwrap();
                }
                _ => panic!(),
            }
        };
        for id in nodes.iter().copied().filter(|id| *id != source_root) {
            let expected = raw.typed_bindings.typed_at(SOURCE_ID, id).unwrap();
            let wrong = if expected == root { call } else { root };
            for actual in [None, Some(wrong)] {
                let changed = Changed(raw.typed_bindings, id, actual);
                let plan = ClassStatePicklePlan {
                    typed_bindings: &changed,
                    source: raw.source.clone(),
                    constructor: raw.constructor.clone(),
                    ..*raw
                };
                let error = plan
                    .validate()
                    .and_then(|p| p.validate_method_bodies())
                    .unwrap_err();
                assert!(
                    matches!(error,PickleError::BodyBinding{tree,actual:found,..} if tree==id && found==actual),
                    "{error:?}"
                );
                assert_eq!(before, raw.store.checkpoint());
                bindings += 1;
            }
        }
        for id in nodes {
            let mut ast = AstArena::<Untyped>::new();
            for (_, node) in raw.source_ast.iter() {
                ast.alloc(node.clone());
            }
            let span = ast.get(id).position.unwrap().span();
            ast.get_mut(id).position = Some(dotty::core::SourceSpan::new(
                SourceId::from_index(2554),
                span,
            ));
            let plan = ClassStatePicklePlan {
                source_ast: &ast,
                source: raw.source.clone(),
                constructor: raw.constructor.clone(),
                ..*raw
            };
            let error = plan
                .validate()
                .and_then(|p| p.validate_method_bodies())
                .unwrap_err();
            assert!(
                matches!(error,PickleError::SourceSpan{expected,actual} if expected==SOURCE_ID && actual==SourceId::from_index(2554))
                    || matches!(error,PickleError::BodySpan{tree} if Some(tree)==raw.typed_bindings.typed_at(SOURCE_ID,id)),
                "{ty}/{id:?}: {error:?}"
            );
            assert_eq!(before, raw.store.checkpoint());
            source_spans += 1;
        }
        let TreeKind::Typed(cast) = raw.typed_ast.get(root).kind else {
            panic!()
        };
        let wrong = match ty {
            "Int" => raw.definitions.boolean,
            "Long" => raw.definitions.double,
            "Double" => raw.definitions.long,
            _ => raw.definitions.int,
        };
        for mutation in 0..5 {
            let mut ast = AstArena::<Typed>::new();
            for (_, node) in raw.typed_ast.iter() {
                ast.alloc(node.clone());
            }
            match mutation {
                0 => ast.get_mut(root).ty = wrong,
                1 => ast.get_mut(cast.tpt).ty = wrong,
                2 => ast.get_mut(cast.tpt).kind = ast.get(call).kind.clone(),
                3 => {
                    let TreeKind::Typed(c) = &mut ast.get_mut(root).kind else {
                        panic!()
                    };
                    c.expr = root;
                }
                4 => {
                    let span = ast.get(root).position.unwrap().span();
                    ast.get_mut(root).position = Some(dotty::core::SourceSpan::new(
                        SourceId::from_index(2554),
                        span,
                    ));
                }
                _ => unreachable!(),
            }
            let plan = ClassStatePicklePlan {
                typed_ast: &ast,
                source: raw.source.clone(),
                constructor: raw.constructor.clone(),
                ..*raw
            };
            assert!(
                plan.validate()
                    .and_then(|p| p.validate_method_bodies())
                    .is_err(),
                "{ty}/{arity}/{injected}/{mutation}"
            );
            assert_eq!(before, raw.store.checkpoint());
        }
        let checked = raw.validate().unwrap();
        for projection in [
            ProjectionLimits {
                max_items: 1,
                ..Default::default()
            },
            ProjectionLimits {
                max_expression_depth: 1,
                ..Default::default()
            },
        ] {
            assert!(matches!(
                checked.pickle_with_limits(PickleLimits {
                    projection,
                    ..Default::default()
                }),
                Err(PickleError::LimitExceeded { .. })
            ));
            assert_eq!(before, raw.store.checkpoint());
        }
        batch.classes[1].tasty_plan.pickle().unwrap();
        (bindings, source_spans)
    }
    let mut bindings = 0;
    let mut source_spans = 0;
    for (ty, literal) in RESULTS {
        for arity in 0..=2 {
            for injected in [false, true] {
                let text = source(ty, literal, arity, injected, 2);
                let (b, s) = dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
                    &text,
                    "AscribedCallResults.scala",
                    SOURCE_ID,
                    |batch| check(batch, ty, arity, injected),
                )
                .unwrap();
                bindings += b;
                source_spans += s;
            }
        }
    }
    assert_eq!(bindings, 792);
    assert_eq!(source_spans, 432);
    println!("Authenticated {bindings} missing/wrong ascribed-result bindings");
    let text = source("Int", "7", 1, false, 2);
    for expr in [
        "({target.accept(x)}:Int)",
        "target.accept(target.accept(x))",
        "if (true) target.accept(x) else x",
        "{val y=target.accept(x);y}",
        "{target.accept(x);x}",
        "(target.accept(x):Long)",
        "(target.accept(x):Unit)",
    ] {
        assert!(
            dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &text.replace("target.accept(x)", expr),
                "Excluded.scala",
                SOURCE_ID
            )
            .is_err(),
            "{expr}"
        );
    }
}

#[test]
fn ascribed_results_audit_every_instruction_receiver_bound_and_target_read_only() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_jvm_tasty_contract::*;
    let mut corruptions = 0;
    for (ty, literal) in RESULTS {
        for arity in 0..=2 {
            for injected in [false, true] {
                let text = source(ty, literal, arity, injected, 2);
                let output = emit(&text);
                let artifacts = JvmTastyBatchArtifacts {
                    classfiles: output
                        .classes()
                        .iter()
                        .map(|p| JvmTastyClassFileArtifact {
                            classfile_path: p.classfile_path().into(),
                            classfile_bytes: p.classfile_bytes().into(),
                        })
                        .collect(),
                    sidecars: output
                        .classes()
                        .iter()
                        .map(|p| JvmTastySidecarArtifact {
                            tasty_path: p.tasty_path().into(),
                            tasty_bytes: p.tasty_bytes().into(),
                        })
                        .collect(),
                };
                let bytes = &artifacts.classfiles[1].classfile_bytes;
                let file = ClassFile::decode(&mut Reader::new(bytes)).unwrap();
                let method = file
                    .methods
                    .iter()
                    .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
                    .unwrap();
                let [Attribute::Code(code)] = method.attributes.as_slice() else {
                    panic!()
                };
                let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                let length = code.code.len();
                dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
                    &text,
                    "AscribedCallResults.scala",
                    SOURCE_ID,
                    |batch| {
                        let plans: Vec<_> = batch.classes.iter().map(|c| c.tasty_plan).collect();
                        let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                        let before = batch.jvm_unit.store.checkpoint();
                        validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
                        for mutation in 0..length + 2 {
                            let mut bad = artifacts.clone();
                            let bytes = &mut bad.classfiles[1].classfile_bytes;
                            match mutation {
                                n if n < length => bytes[offset + n] ^= 0x55,
                                n if n == length => bytes[offset - 7] += 1,
                                _ => bytes[offset - 5] += 1,
                            }
                            let error =
                                validate_jvm_tasty_batch_artifacts(&proof, bad).unwrap_err();
                            assert!(
                                matches!(
                                    error,
                                    JvmTastyContractError::BatchArtifact { class_index: 1, .. }
                                ),
                                "{ty}/{arity}/{injected}/{mutation}: {error:?}"
                            );
                            assert_eq!(before, batch.jvm_unit.store.checkpoint());
                            corruptions += 1;
                        }
                    },
                )
                .unwrap();
            }
        }
    }
    println!("Rejected {corruptions} ascribed-result code/bound corruptions");
}

fn fixture_source(kind: &str) -> String {
    let source = match kind {
        "noarg" => include_str!("../fixtures/jvm_tasty_noarg_results/CrossClassResults.scala"),
        "arguments" => {
            include_str!("../fixtures/jvm_tasty_ascribed_arguments/AscribedArguments.scala")
        }
        _ => unreachable!(),
    };
    let mut counts = [0; 6];
    let result = source
        .lines()
        .map(|line| {
            let Some((header, body)) = line.split_once(" = ") else {
                return line.to_owned();
            };
            if !body.starts_with("target.") && !body.starts_with("inner.") {
                return line.to_owned();
            }
            let ty = header.rsplit_once(':').unwrap().1.trim();
            let index = RESULTS.iter().position(|(t, _)| *t == ty).unwrap();
            counts[index] += 1;
            format!("{header} = ((({body}):{ty}):{ty})")
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    assert_eq!(
        counts,
        if kind == "noarg" {
            [12, 2, 2, 2, 2, 10]
        } else {
            [35, 16, 14, 14, 15, 10]
        }
    );
    result
}
fn write_fixtures(label: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "dotty-ascribed-call-results-{label}-{}",
        std::process::id()
    ));
    for kind in ["noarg", "arguments"] {
        let output = emit(&fixture_source(kind));
        let directory = root.join(kind);
        assert_eq!(output.classes().len(), if kind == "noarg" { 11 } else { 3 });
        std::fs::create_dir_all(directory.join("example")).unwrap();
        for pair in output.classes() {
            std::fs::write(
                directory.join(pair.classfile_path()),
                pair.classfile_bytes(),
            )
            .unwrap();
            std::fs::write(directory.join(pair.tasty_path()), pair.tasty_bytes()).unwrap();
        }
    }
    root
}
#[test]
fn ascribed_results_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    let root = write_fixtures("java");
    for (kind, fixture, checks) in [
        ("noarg", "noarg_results", 428),
        ("arguments", "if_arguments", 73212),
    ] {
        let directory = root.join(kind);
        let client = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/jvm_tasty_{fixture}/JavaConsumer.java"
        ));
        let compiled = std::process::Command::new("javac")
            .args(["--release", "21", "-cp"])
            .arg(&directory)
            .arg("-d")
            .arg(&directory)
            .arg(client)
            .output()
            .unwrap();
        assert!(
            compiled.status.success(),
            "{}",
            String::from_utf8_lossy(&compiled.stderr)
        );
        let run = std::process::Command::new("java")
            .args(["-Xverify:all", "-ea", "-cp"])
            .arg(&directory)
            .arg("JavaConsumer")
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            format!("OK {checks} checks")
        );
    }
    std::fs::remove_dir_all(root).unwrap();
}
#[test]
fn ascribed_results_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixtures("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_ascribed_call_results/run.py"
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
    assert!(stdout.contains("Ascribed primitive call results accepted by pinned Scala 3.9"));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
