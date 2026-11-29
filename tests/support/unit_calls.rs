use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{
    PairedArtifactError, PairedJvmTastyArtifacts, emit_paired_jvm_tasty_class,
};
#[test]
fn unit_if_literals_compose_without_method_returns() {
    for rhs in [
        "if b then () else ()",
        "if b then ()",
        "if b && b then () else ()",
    ] {
        emit_paired_jvm_tasty_class(
            &format!("package example; class UnitCalls {{def f(b: Boolean): Unit = {rhs}}}"),
            "UnitCalls.scala",
            SourceId::from_index(2487),
        )
        .unwrap();
    }
}

#[test]
fn pinned_unit_call_reference_retains_complete_selected_methods() {
    let oracle = include_str!("../fixtures/jvm_tasty_unit_calls/oracle.txt");
    for name in ["forward", "ordered", "noarg", "choose", "returned"] {
        assert!(oracle.contains(&format!("def {name}(")), "{name}");
    }
}

const SOURCE: &str = include_str!("../fixtures/jvm_tasty_unit_calls/UnitCalls.scala");
const SOURCE_ID: SourceId = SourceId::from_index(2487);

fn fixture(id: SourceId) -> PairedJvmTastyArtifacts {
    emit_paired_jvm_tasty_class(SOURCE, "UnitCalls.scala", id).unwrap()
}

fn emit(methods: &str) -> Result<PairedJvmTastyArtifacts, PairedArtifactError> {
    emit_paired_jvm_tasty_class(
        &format!("package example; class UnitCalls {{{methods}}}"),
        "UnitCalls.scala",
        SOURCE_ID,
    )
}

fn publish(label: &str) -> std::path::PathBuf {
    let pair = fixture(SOURCE_ID);
    let out = std::env::temp_dir().join(format!("dotty-unit-calls-{label}-{}", std::process::id()));
    std::fs::create_dir_all(out.join("example")).unwrap();
    std::fs::write(out.join(pair.classfile_path()), pair.classfile_bytes()).unwrap();
    std::fs::write(out.join(pair.tasty_path()), pair.tasty_bytes()).unwrap();
    out
}

#[test]
fn unit_calls_fixture_is_deterministic_in_fresh_sessions() {
    let first = fixture(SOURCE_ID);
    let second = fixture(SourceId::from_index(2488));
    assert_eq!(first.classfile_bytes(), second.classfile_bytes());
    assert_eq!(first.tasty_bytes(), second.tasty_bytes());
}

#[test]
fn unit_calls_values_callee_effects_and_exceptions_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    let directory = publish("java");
    let client = directory.join("JavaConsumer.java");
    std::fs::write(
        &client,
        include_str!("../fixtures/jvm_tasty_unit_calls/JavaConsumer.java"),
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
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "OK 70 checks");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn pinned_scala_consumes_original_and_recompiled_unit_calls_artifacts() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = publish("scala");
    let result = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_unit_calls/run.py"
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
fn unit_calls_keep_void_descriptors_exact_loads_and_empty_if_join_stacks() {
    use dotty_classfile::{
        attribute::Attribute,
        class_file::ClassFile,
        constant_pool::{ConstantPoolEntry, ConstantPoolIndex},
        reader::Reader,
    };
    let pair = fixture(SOURCE_ID);
    let class = ClassFile::decode(&mut Reader::new(pair.classfile_bytes())).unwrap();
    for (name, descriptor, prefix, target, stack, locals) in [
        (
            "forward",
            "(IJZFD)V",
            &[0x2a, 0x1b, 0x20, 0x15, 4, 0x17, 5, 0x18, 6][..],
            "sink",
            8,
            8,
        ),
        ("noarg", "()V", &[0x2a][..], "ping", 1, 1),
        ("returned", "()V", &[0x2a][..], "ping", 1, 1),
        ("ascribed", "()V", &[0x2a][..], "ping", 1, 1),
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
        assert_eq!((code.max_stack, code.max_locals), (stack, locals));
        assert_eq!(&code.code[..prefix.len()], prefix);
        assert_eq!(code.code.len(), prefix.len() + 4);
        assert_eq!(code.code[prefix.len()], 0xb6);
        assert_eq!(code.code.last(), Some(&0xb1));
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
            Ok("example/UnitCalls")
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
    for (name, pcs) in [
        ("choose", vec![11, 15]),
        ("maybe", vec![11]),
        ("emptyIf", vec![7]),
        ("emptyMaybe", vec![7]),
    ] {
        let method = class
            .methods
            .iter()
            .find(|m| class.constant_pool.utf8(m.name_index) == Ok(name))
            .unwrap();
        let [Attribute::Code(code)] = method.attributes.as_slice() else {
            panic!()
        };
        assert_eq!(
            class.constant_pool.utf8(method.descriptor_index),
            Ok("(Z)V")
        );
        assert_eq!((code.max_stack, code.max_locals), (1, 2));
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
        assert_eq!(usize::from(r.read_u16().unwrap()), pcs.len());
        let mut pc = -1;
        for expected in pcs {
            assert_eq!(r.read_u8().unwrap(), 255);
            pc += i32::from(r.read_u16().unwrap()) + 1;
            assert_eq!(pc, expected);
            assert_eq!(r.read_u16().unwrap(), 2);
            assert_eq!(r.read_u8().unwrap(), 7);
            assert_eq!(
                class
                    .constant_pool
                    .class_name(ConstantPoolIndex(r.read_u16().unwrap())),
                Ok("example/UnitCalls")
            );
            assert_eq!(r.read_u8().unwrap(), 1);
            assert_eq!(r.read_u16().unwrap(), 0);
        }
        assert_eq!(r.remaining(), 0);
    }
}

#[test]
fn unit_calls_compose_with_existing_primitive_argument_expressions_and_contexts() {
    for (ty, value) in [
        ("Int", "2"),
        ("Boolean", "true"),
        ("Long", "9000000000L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        let base = format!("def sink(x: {ty}): Unit = (); def id(x: {ty}): {ty} = x;");
        for method in [
            format!("def f(x: {ty}): Unit = this.sink(id(x))"),
            format!("def f(): Unit = sink({value})"),
            format!(
                "def f(x: {ty}): Unit = {{var saved: {ty} = {value}; saved = id(x); sink(saved)}}"
            ),
            format!("def f(x: {ty}): Unit = sink((x: {ty}))"),
            format!("def f(x: {ty},b: Boolean): Unit = sink(if b then x else {value})"),
            format!(
                "def f(x: {ty},i: Int): Unit = sink(i match {{case n if n > 0 => x; case _ => {value}}})"
            ),
            format!("def f(x: {ty}): Unit = sink({{val saved: {ty} = id(x); saved}})"),
            format!(
                "def f(x: {ty},b: Boolean): Unit = if b then return sink(x) else sink({value})"
            ),
            format!(
                "def f(x: {ty},n: Int): Unit = {{var i: Int = n; while i > 0 do {{sink(x); i = i - 1}}}}"
            ),
        ] {
            emit(&format!("{base}{method}")).unwrap_or_else(|e| panic!("{method}: {e:?}"));
        }
        for (result, literal) in [
            ("Int", "1"),
            ("Boolean", "true"),
            ("Long", "1L"),
            ("Float", "0f"),
            ("Double", "0d"),
        ] {
            emit(&format!(
                "{base}def f(x: {ty}): {result} = {{sink(x); {literal}}}"
            ))
            .unwrap();
        }
    }
    let source = "package example; class First {def ping(): Unit = ();def run(): Unit = ping()};class Second {def ping(): Unit = ();def run(): Unit = this.ping()}";
    let first =
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(source, "Batch.scala", SOURCE_ID)
            .unwrap();
    let second = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        source,
        "Batch.scala",
        SourceId::from_index(2488),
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

#[test]
fn unit_call_boundaries_reject_before_artifact_publication() {
    use dotty::jvm_tasty_plan::PairedPlanError;
    use dotty_tasty_pickler::UnsupportedFeature;
    for (methods, feature) in [
        (
            "private def sink(x: Int): Unit = ();def f(x: Int): Unit = sink(x)",
            UnsupportedFeature::ClassMembers,
        ),
        (
            "def sink(x: Int) = ();def f(x: Int): Unit = sink(x)",
            UnsupportedFeature::ResultTypeSyntax,
        ),
        (
            "def sink(x: Int)(y: Int): Unit = ();def f(x: Int): Unit = sink(x)(x)",
            UnsupportedFeature::ParameterClauses,
        ),
        (
            "def sink(x: Long): Unit = ();def f(x: Long): Unit = sink({return; x})",
            UnsupportedFeature::BodyExpression,
        ),
    ] {
        let error = emit(methods).unwrap_err();
        let detail = match error {
            PairedArtifactError::Plan(PairedPlanError::Tasty(e))
            | PairedArtifactError::Plan(PairedPlanError::Contract(
                dotty_jvm_tasty_contract::JvmTastyContractError::TastyPlan(e),
            )) => e,
            other => panic!("{methods}: {other:?}"),
        };
        assert!(
            matches!(detail,dotty_tasty_pickler::PickleError::Unsupported{feature:actual,..} if actual==feature),
            "{methods}: {detail:?}"
        );
    }
    let error =
        emit("def sink(using x: Int): Unit = ();def f(x: Int): Unit = sink(using x)").unwrap_err();
    assert!(
        matches!(
            error,
            PairedArtifactError::Plan(PairedPlanError::Contract(
                dotty_jvm_tasty_contract::JvmTastyContractError::TastyPlan(
                    dotty_tasty_pickler::PickleError::MalformedType {
                        role: dotty_tasty_pickler::TypeRole::Parameter,
                        ..
                    }
                )
            ))
        ),
        "{error:?}"
    );
    for methods in [
        "def sink(x: Unit): Unit = x;def f(): Unit = sink(())",
        "def sink: Unit = ();def f(): Unit = sink",
        "def sink(x: Long): Unit = ();def f(x: Double): Unit = sink(x)",
    ] {
        assert!(
            matches!(emit(methods), Err(PairedArtifactError::Plan(_))),
            "{methods}"
        );
    }
}
