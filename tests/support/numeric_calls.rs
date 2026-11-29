use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{
    PairedArtifactError, PairedJvmTastyArtifacts, emit_paired_jvm_tasty_class,
};

const SOURCE: &str = include_str!("../fixtures/jvm_tasty_numeric_calls/NumericCalls.scala");
const SOURCE_ID: SourceId = SourceId::from_index(2486);

fn fixture(id: SourceId) -> PairedJvmTastyArtifacts {
    emit_paired_jvm_tasty_class(SOURCE, "NumericCalls.scala", id).unwrap()
}

fn emit(methods: &str) -> Result<PairedJvmTastyArtifacts, PairedArtifactError> {
    emit_paired_jvm_tasty_class(
        &format!("package example; class NumericCalls {{{methods}}}"),
        "NumericCalls.scala",
        SOURCE_ID,
    )
}

fn publish(label: &str) -> std::path::PathBuf {
    let pair = fixture(SOURCE_ID);
    let out = std::env::temp_dir().join(format!(
        "dotty-numeric-calls-{label}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(out.join("example")).unwrap();
    std::fs::write(out.join(pair.classfile_path()), pair.classfile_bytes()).unwrap();
    std::fs::write(out.join(pair.tasty_path()), pair.tasty_bytes()).unwrap();
    out
}

#[test]
fn numeric_calls_fixture_is_deterministic_in_fresh_sessions() {
    let first = fixture(SOURCE_ID);
    let second = fixture(SourceId::from_index(2487));
    assert_eq!(first.classfile_bytes(), second.classfile_bytes());
    assert_eq!(first.tasty_bytes(), second.tasty_bytes());
}

#[test]
fn numeric_calls_values_callee_effects_and_exceptions_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    let directory = publish("java");
    let client = directory.join("JavaConsumer.java");
    std::fs::write(
        &client,
        include_str!("../fixtures/jvm_tasty_numeric_calls/JavaConsumer.java"),
    )
    .unwrap();
    let compile = std::process::Command::new("javac")
        .args(["--release", "21", "-cp"])
        .arg(&directory)
        .arg("-d")
        .arg(&directory)
        .arg(client)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "{}",
        String::from_utf8_lossy(&compile.stderr)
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
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "OK 510 checks");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn pinned_scala_consumes_original_and_recompiled_numeric_calls_artifacts() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = publish("scala");
    let result = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_numeric_calls/run.py"
        ))
        .arg(&directory)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    println!("{}", String::from_utf8_lossy(&result.stdout));
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn numeric_calls_keep_exact_virtual_targets_descriptors_and_slots() {
    use dotty_classfile::{
        attribute::Attribute,
        class_file::ClassFile,
        constant_pool::{ConstantPoolEntry, ConstantPoolIndex},
        reader::Reader,
    };
    let pair = fixture(SOURCE_ID);
    let class = ClassFile::decode(&mut Reader::new(pair.classfile_bytes())).unwrap();
    for (name, descriptor, prefix, target, stack, locals, ret) in [
        ("explicitL", "(J)J", &[0x2a, 0x1f][..], "idL", 3, 3, 0xad),
        ("explicitF", "(F)F", &[0x2a, 0x23][..], "idF", 2, 2, 0xae),
        ("explicitD", "(D)D", &[0x2a, 0x27][..], "idD", 3, 3, 0xaf),
        ("noargCallL", "()J", &[0x2a][..], "noargL", 2, 1, 0xad),
        ("noargCallF", "()F", &[0x2a][..], "noargF", 1, 1, 0xae),
        ("noargCallD", "()D", &[0x2a][..], "noargD", 2, 1, 0xaf),
        (
            "mixedCall",
            "(IJZFDJ)D",
            &[0x2a, 0x1b, 0x20, 0x15, 4, 0x17, 5, 0x18, 6, 0x16, 8][..],
            "mixed",
            10,
            10,
            0xaf,
        ),
    ] {
        let method = class
            .methods
            .iter()
            .find(|m| class.constant_pool.utf8(m.name_index) == Ok(name))
            .unwrap();
        assert_eq!(
            class.constant_pool.utf8(method.descriptor_index),
            Ok(descriptor)
        );
        let [Attribute::Code(code)] = method.attributes.as_slice() else {
            panic!()
        };
        assert_eq!((code.max_stack, code.max_locals), (stack, locals), "{name}");
        assert_eq!(&code.code[..prefix.len()], prefix);
        assert_eq!(code.code.len(), prefix.len() + 4);
        assert_eq!(code.code[prefix.len()], 0xb6);
        assert_eq!(code.code.last(), Some(&ret));
        let index = ConstantPoolIndex(u16::from_be_bytes([
            code.code[prefix.len() + 1],
            code.code[prefix.len() + 2],
        ]));
        let Some(ConstantPoolEntry::Methodref {
            class_index,
            name_and_type_index,
        }) = class.constant_pool.get(index)
        else {
            panic!()
        };
        assert_eq!(
            class.constant_pool.class_name(*class_index),
            Ok("example/NumericCalls")
        );
        let Some(ConstantPoolEntry::NameAndType {
            name_index,
            descriptor_index,
        }) = class.constant_pool.get(*name_and_type_index)
        else {
            panic!()
        };
        assert_eq!(class.constant_pool.utf8(*name_index), Ok(target));
        assert_eq!(class.constant_pool.utf8(*descriptor_index), Ok(descriptor));
    }
}

#[test]
fn numeric_call_argument_joins_keep_receiver_and_exact_verifier_kind() {
    use dotty_classfile::{
        attribute::Attribute, class_file::ClassFile, constant_pool::ConstantPoolIndex,
        reader::Reader,
    };
    let pair = fixture(SOURCE_ID);
    let class = ClassFile::decode(&mut Reader::new(pair.classfile_bytes())).unwrap();
    for (name, kind, join, stack, locals) in [
        ("argumentL", 4, 12, 3, 4),
        ("argumentF", 2, 11, 2, 3),
        ("argumentD", 3, 12, 3, 4),
    ] {
        let method = class
            .methods
            .iter()
            .find(|m| class.constant_pool.utf8(m.name_index) == Ok(name))
            .unwrap();
        let [Attribute::Code(code)] = method.attributes.as_slice() else {
            panic!()
        };
        assert_eq!((code.max_stack, code.max_locals), (stack, locals));
        let raw = code
            .attributes
            .iter()
            .find_map(|a| match a {
                Attribute::Other(raw)
                    if class.constant_pool.utf8(raw.name_index) == Ok("StackMapTable") =>
                {
                    Some(raw.bytes)
                }
                _ => None,
            })
            .unwrap();
        let mut r = Reader::new(raw);
        let types = |r: &mut Reader<'_>| {
            (0..r.read_u16().unwrap())
                .map(|_| {
                    let tag = r.read_u8().unwrap();
                    if tag == 7 {
                        let index = ConstantPoolIndex(r.read_u16().unwrap());
                        assert_eq!(
                            class.constant_pool.class_name(index),
                            Ok("example/NumericCalls")
                        );
                    }
                    tag
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(r.read_u16().unwrap(), 2);
        let mut previous = -1;
        for (pc, expected_stack) in [(9, vec![7]), (join, vec![7, kind])] {
            assert_eq!(r.read_u8().unwrap(), 255);
            previous += i32::from(r.read_u16().unwrap()) + 1;
            assert_eq!(previous, pc);
            assert_eq!(types(&mut r), [7, 1, kind]);
            assert_eq!(types(&mut r), expected_stack);
        }
    }
}

#[test]
fn numeric_calls_compose_with_existing_primitive_contexts() {
    for (ty, literal, pattern) in [
        ("Long", "9223372036854775807L", "0L"),
        ("Float", "-0.0f", "0.0f"),
        ("Double", "4.9e-324", "0.0d"),
    ] {
        let base = format!(
            "def id(x: {ty}): {ty} = x; def pred(x: {ty}): Boolean = true; def score(x: {ty}): Int = 2;"
        );
        for method in [
            format!("def f(): {ty} = id({literal})"),
            format!("def f(x: {ty}): {ty} = {{val saved = id(x); saved}}"),
            format!("def f(x: {ty}): {ty} = id((x: {ty}))"),
            format!(
                "def f(x: {ty}, b: Boolean): {ty} = id(b match {{case true => x; case false => {literal}}})"
            ),
            format!("def f(x: {ty}): {ty} = id({{val saved: {ty} = x; saved}})"),
            format!("def f(x: {ty}, b: Boolean): {ty} = {{if b then return id(x); {literal}}}"),
            format!(
                "def f(x: {ty}, b: Boolean): {ty} = if b then return id(x) else return id({literal})"
            ),
            format!("def f(x: {ty}): Int = id(x) match {{case {pattern} => 1; case _ => 2}}"),
            format!("def f(x: {ty}): Unit = id(x)"),
            format!("def f(x: {ty}, n: Int): {ty} = if n > 0 then f(x, n - 1) else id(x)"),
            format!("def f(x: {ty}): Int = score(id(x))"),
            format!("def f(x: {ty}): Boolean = pred(id(x))"),
        ] {
            emit(&format!("{base}{method}")).unwrap_or_else(|e| panic!("{method}: {e:?}"));
        }
    }
}

#[test]
fn numeric_calls_reject_unsupported_signatures_and_arguments_before_artifacts() {
    use dotty::jvm_tasty_plan::PairedPlanError;
    use dotty_jvm_tasty_contract::JvmTastyContractError;
    use dotty_tasty_pickler::{PickleError, UnsupportedFeature};
    for ty in ["Long", "Float", "Double"] {
        for (mode, methods) in [
            format!("private def id(x: {ty}): {ty} = x; def f(x: {ty}): {ty} = id(x)"),
            format!("def id(x: {ty}) = x; def f(x: {ty}): {ty} = id(x)"),
            format!("def id(using x: {ty}): {ty} = x; def f(x: {ty}): {ty} = id(using x)"),
            format!("def id(x: {ty})(y: {ty}): {ty} = y; def f(x: {ty}): {ty} = id(x)(x)"),
            format!("def id(x: {ty}): {ty} = x; def f(x: Int): {ty} = id(x)"),
            format!("def id(x: {ty}): {ty} = x; def f(x: {ty}): {ty} = id({{return x; x}})"),
            format!("def sink(x: {ty}): Unit = (); def f(x: {ty}): Unit = sink(x)"),
        ]
        .into_iter()
        .enumerate()
        {
            let error = emit(&methods).unwrap_err();
            if mode == 4 {
                assert!(
                    matches!(
                        error,
                        PairedArtifactError::Plan(PairedPlanError::Typer(
                            dotty::typer::TyperError::ApplicationArgumentTypeMismatch {
                                argument_index: 0,
                                ..
                            }
                        ))
                    ),
                    "{methods}: {error:?}"
                );
                continue;
            }
            let detail = match error {
                PairedArtifactError::Plan(PairedPlanError::Tasty(e))
                | PairedArtifactError::Plan(PairedPlanError::Contract(
                    JvmTastyContractError::TastyPlan(e),
                )) => e,
                other => panic!("{methods}: {other:?}"),
            };
            let feature = match mode {
                0 => UnsupportedFeature::ClassMembers,
                1 => UnsupportedFeature::ResultTypeSyntax,
                2 | 3 => UnsupportedFeature::ParameterClauses,
                5 => UnsupportedFeature::BodyExpression,
                6 => {
                    assert!(
                        matches!(detail, PickleError::BodyType { .. }),
                        "{methods}: {detail:?}"
                    );
                    continue;
                }
                _ => unreachable!(),
            };
            assert!(
                matches!(detail, PickleError::Unsupported { feature: actual, .. } if actual == feature),
                "{methods}: {detail:?}"
            );
        }
    }
    let error = emit("def id(x: Long): Long = x; def f(x: Double): Long = id(x)").unwrap_err();
    assert!(matches!(
        error,
        PairedArtifactError::Plan(dotty::jvm_tasty_plan::PairedPlanError::Typer(
            dotty::typer::TyperError::ApplicationArgumentTypeMismatch { .. }
        ))
    ));
}

#[test]
fn numeric_calls_require_each_source_edge_and_enforce_projection_depth() {
    use dotty::core::{TreeId, Typed, Untyped, ast::TreeKind};
    use dotty_tasty_pickler::{
        ClassStatePicklePlan, LimitKind, PickleError, PickleLimits, ProjectionLimits,
        SourceTypedBindings,
    };
    struct Missing<'a> {
        original: &'a dyn SourceTypedBindings,
        removed: TreeId<Untyped>,
    }
    impl SourceTypedBindings for Missing<'_> {
        fn typed_at(&self, source: SourceId, tree: TreeId<Untyped>) -> Option<TreeId<Typed>> {
            if tree == self.removed {
                None
            } else {
                self.original.typed_at(source, tree)
            }
        }
    }
    for ty in ["Long", "Float", "Double"] {
        let source = format!(
            "package example; class NumericCalls {{def id(x: {ty}): {ty} = x; def f(x: {ty}): {ty} = this.id(id(x))}}"
        );
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_class_plan(
            &source, "NumericCalls.scala", SOURCE_ID, |paired| {
                let raw = paired.tasty_plan.plan();
                let before = format!("{:?}{:?}{:?}", raw.store, raw.source_ast, raw.typed_ast);
                let (root, call, select) = raw.source_ast.iter().find_map(|(id, node)| {
                    let TreeKind::Apply(call) = &node.kind else { return None };
                    let TreeKind::Select(select) = &raw.source_ast.get(call.function).kind else { return None };
                    Some((id, call, select))
                }).unwrap();
                for removed in [root, call.function, select.qualifier, call.args[0]] {
                    let bindings = Missing { original: raw.typed_bindings, removed };
                    let candidate = ClassStatePicklePlan { typed_bindings: &bindings,
                        source: raw.source.clone(), constructor: raw.constructor.clone(), ..*raw };
                    let error = candidate.validate().and_then(|p| p.validate_method_bodies()).unwrap_err();
                    assert!(if removed == root { matches!(error, PickleError::MissingBody { .. }) }
                        else { matches!(error, PickleError::BodyBinding { tree, actual: None, .. } if tree == removed) }, "{ty}: {error:?}");
                }
                let error = paired.tasty_plan.pickle_with_limits(PickleLimits {
                    projection: ProjectionLimits {max_expression_depth: 0, ..Default::default()},
                    ..Default::default()
                }).unwrap_err();
                assert_eq!(error, PickleError::LimitExceeded {kind: LimitKind::ExpressionDepth, limit: 0});
                assert_eq!(before, format!("{:?}{:?}{:?}", raw.store, raw.source_ast, raw.typed_ast));
            },
        ).unwrap();
    }
}

#[test]
fn numeric_calls_keep_class_identity_in_deterministic_batches() {
    let source = "package example; class First {def id(x: Long): Long = x; def f(x: Long): Long = id(x)}; class Second {def id(x: Double): Double = x; def f(x: Double): Double = this.id(x)}";
    let first =
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(source, "Batch.scala", SOURCE_ID)
            .unwrap();
    let second = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        source,
        "Batch.scala",
        SourceId::from_index(2487),
    )
    .unwrap();
    assert_eq!(first.classes().len(), 2);
    for ((a, b), name) in first
        .classes()
        .iter()
        .zip(second.classes())
        .zip(["First", "Second"])
    {
        assert_eq!(a.classfile_path(), format!("example/{name}.class"));
        assert_eq!(a.classfile_bytes(), b.classfile_bytes());
        assert_eq!(a.tasty_bytes(), b.tasty_bytes());
    }
}
