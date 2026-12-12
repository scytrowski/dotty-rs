use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2548);
fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "ParenthesizedLeaves.scala",
        SOURCE_ID,
    )
    .unwrap_or_else(|e| panic!("{e:?}\n{text}"))
}

fn source(ty: &str, value: &str, injected: bool, style: usize) -> String {
    super::if_call_arguments::source(ty, &format!("(({value}))"), injected, style)
}
fn control(ty: &str, value: &str, injected: bool, style: usize) -> String {
    super::if_call_arguments::source(ty, value, injected, style)
        .replace(&format!("({value})"), value)
}
type CodeFingerprint = (String, u16, u16, Vec<u8>, Vec<(String, Vec<u8>)>);
pub(super) fn code(
    output: &dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts,
) -> CodeFingerprint {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    let file = ClassFile::decode(&mut Reader::new(output.classes()[1].classfile_bytes())).unwrap();
    let method = file
        .methods
        .iter()
        .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
        .unwrap();
    let [Attribute::Code(c)] = method.attributes.as_slice() else {
        panic!()
    };
    let attrs = c
        .attributes
        .iter()
        .map(|a| {
            let Attribute::Other(a) = a else { panic!() };
            (
                file.constant_pool.utf8(a.name_index).unwrap().to_owned(),
                a.bytes.to_vec(),
            )
        })
        .collect();
    (
        file.constant_pool
            .utf8(method.descriptor_index)
            .unwrap()
            .to_owned(),
        c.max_stack,
        c.max_locals,
        c.code.to_vec(),
        attrs,
    )
}
#[test]
fn parenthesized_leaves_work_for_all_primitive_formals_fields_and_literals() {
    emit(&super::field_call_arguments::source(
        "Int",
        "7",
        true,
        false,
        false,
        Some("(seed)"),
    ));
    for (ty, literals) in super::literal_sibling_arguments::LITERALS {
        for value in ["x", "seed", "this.seed"]
            .into_iter()
            .chain(literals.iter().copied())
        {
            emit(&source(ty, value, false, 0));
        }
        // Move the previous field contract's exact parenthesized negative.
        emit(&super::if_call_arguments::source(ty, "(seed)", false, 0));
    }
}
#[test]
fn parenthesized_leaves_preserve_full_code_frames_bounds_and_deterministic_artifacts() {
    let mut cases = 0;
    for (ty, literals) in super::literal_sibling_arguments::LITERALS {
        for value in ["x", "seed", "this.seed"]
            .into_iter()
            .chain(literals.iter().copied())
        {
            for injected in [false, true] {
                for style in 0..6 {
                    let text = source(ty, value, injected, style);
                    let wrapped = emit(&text);
                    let plain = emit(&control(ty, value, injected, style));
                    assert_eq!(
                        code(&wrapped),
                        code(&plain),
                        "{ty}/{value}/{injected}/{style}"
                    );
                    let again = emit(&text);
                    for (a, b) in wrapped.classes().iter().zip(again.classes()) {
                        assert_eq!(a.classfile_bytes(), b.classfile_bytes());
                        assert_eq!(a.tasty_bytes(), b.tasty_bytes());
                    }
                    cases += 1;
                }
            }
        }
        let text = source(ty, "this.seed", false, 0)
            .replace(
                &format!("def accept(b: {ty}): {ty} = b"),
                &format!("def accept(b: {ty}): Unit = {{}}"),
            )
            .replace(&format!("target: Target): {ty}"), "target: Target): Unit");
        emit(&text);
    }
    assert_eq!(cases, 528);
}
#[test]
fn parenthesized_leaves_authenticate_wrappers_and_inner_binding_spans_and_cycles_read_only() {
    use dotty::core::{
        SymbolId, TreeId,
        ast::{AstArena, TreeKind, Typed, Untyped, UntypedNode},
    };
    use dotty_tasty_pickler::{ClassStatePicklePlan, LimitKind, PickleError, SourceTypedBindings};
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
    for (ty, _, _) in super::if_call_arguments::TYPES {
        for value in ["x", "seed", "this.seed"] {
            dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
            &source(ty,value,false,0),"ParenthesizedLeaves.scala",SOURCE_ID,|batch| {
            let raw=batch.classes[1].tasty_plan.plan();let before=raw.store.checkpoint();let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};let arg=call.args[0];
            let aliases:Vec<_>=raw.source_ast.iter().filter_map(|(id,_)|(raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(arg)).then_some(id)).collect();assert_eq!(aliases.len(),4);
            let wrappers:Vec<_>=aliases.iter().copied().filter(|id|matches!(raw.source_ast.get(*id).kind,TreeKind::PhaseSpecific(UntypedNode::Parens(_)))).collect();assert_eq!(wrappers.len(),3);
            for id in aliases {for actual in [None,Some(root)] {
                let changed=Changed(raw.typed_bindings,id,actual);let p=ClassStatePicklePlan{typed_bindings:&changed,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                assert!(matches!(p.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:found,..}) if tree==id && found==actual));assert_eq!(before,raw.store.checkpoint());
            }}
            for cycle in [false,true] {
                let mut ast=AstArena::<Untyped>::new();for (_,node) in raw.source_ast.iter(){ast.alloc(node.clone());}
                let id=wrappers[0];if cycle {let TreeKind::PhaseSpecific(UntypedNode::Parens(p))=&mut ast.get_mut(id).kind else {panic!()};p.inner=id;} else {let span=ast.get(id).position.unwrap().span();ast.get_mut(id).position=Some(dotty::core::SourceSpan::new(SourceId::from_index(2549),span));}
                let p=ClassStatePicklePlan{source_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};let error=p.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                if cycle {assert!(matches!(error,PickleError::LimitExceeded{kind:LimitKind::ExpressionDepth,..}));} else {assert!(matches!(error,PickleError::SourceSpan{expected,actual} if expected==SOURCE_ID && actual==SourceId::from_index(2549)));}assert_eq!(before,raw.store.checkpoint());
            }
            batch.classes[1].tasty_plan.pickle().unwrap();
        }).unwrap();
        }
    }
}
#[test]
fn parenthesized_leaves_keep_original_typed_and_wire_literal_bits_and_exclusions() {
    use dotty_tasty::tasty::{DEFDEF_TAG, RawTree, TastyFile};
    for (ty, literals) in super::literal_sibling_arguments::LITERALS {
        for value in literals {
            let wrapped = emit(&source(ty, value, false, 0));
            let plain = emit(&control(ty, value, false, 0));
            let leaf = |out: &dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts| {
                let f = TastyFile::parse_and_validate_scala_3_9(out.classes()[1].tasty_bytes())
                    .unwrap();
                let index = f.ast_address_index().unwrap();
                let method = index
                    .iter()
                    .filter(|n| n.tag == DEFDEF_TAG)
                    .find(|n| {
                        f.render_name(n.decode_defdef_body().unwrap().name).unwrap() == "call"
                    })
                    .unwrap()
                    .decode_defdef_body()
                    .unwrap();
                let RawTree::LengthNode(app) = method.rhs.unwrap() else {
                    panic!()
                };
                let app = app.decode_apply().unwrap();
                let RawTree::Leaf(leaf) = &app.arguments[0] else {
                    panic!()
                };
                (leaf.tag, leaf.value.clone())
            };
            assert_eq!(leaf(&wrapped), leaf(&plain));
        }
    }
    for value in [
        "target",
        "()",
        "(x,x)",
        "target.accept(x)",
        "{val local=x;local}",
        "return x",
    ] {
        assert!(
            dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &source("Int", value, false, 0),
                "Bounds.scala",
                SOURCE_ID
            )
            .is_err(),
            "{value}"
        );
    }
}

fn fixture_source(kind: &str) -> String {
    let source = match kind {
        "literal" => include_str!("../fixtures/jvm_tasty_literal_arguments/LiteralCalls.scala")
            .replace(
                "class Reader {",
                &format!(
                    "class Reader {{{}",
                    (0..130)
                        .map(|i| format!("def padding{i}(): Int = {};", 200000 + i))
                        .collect::<String>()
                ),
            ),
        "field" => {
            include_str!("../fixtures/jvm_tasty_field_arguments/FieldArguments.scala").to_owned()
        }
        _ => unreachable!(),
    };
    let mut calls = 0;
    let mut operands = 0;
    let source = source
        .lines()
        .map(|line| {
            let Some(start) = line.find("target.").or_else(|| line.find("inner.")) else {
                return line.to_owned();
            };
            calls += 1;
            let first = start + line[start..].find('(').unwrap();
            let mut balance = 0;
            let last = line[first..]
                .char_indices()
                .find_map(|(offset, c)| {
                    match c {
                        '(' => balance += 1,
                        ')' => balance -= 1,
                        _ => {}
                    }
                    (balance == 0).then_some(first + offset)
                })
                .unwrap();
            let mut depth = 0;
            let mut mark = first + 1;
            let mut args = Vec::new();
            for (offset, c) in line[first + 1..last].char_indices() {
                let index = first + 1 + offset;
                match c {
                    '(' | '{' | '[' => depth += 1,
                    ')' | '}' | ']' => depth -= 1,
                    ',' if depth == 0 => {
                        args.push(&line[mark..index]);
                        mark = index + 1;
                    }
                    _ => {}
                }
                assert!(depth >= 0);
            }
            assert_eq!(depth, 0);
            args.push(&line[mark..last]);
            operands += args.len();
            format!(
                "{}{}{}",
                &line[..first + 1],
                args.into_iter()
                    .map(|arg| format!("(({arg}))"))
                    .collect::<Vec<_>>()
                    .join(","),
                &line[last..]
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    assert_eq!(calls, if kind == "literal" { 128 } else { 29 });
    assert!(operands >= calls);
    source
}
fn write_fixtures(label: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!(
        "dotty-parenthesized-leaves-{label}-{}",
        std::process::id()
    ));
    for kind in ["literal", "field"] {
        let output = emit(&fixture_source(kind));
        let directory = root.join(kind);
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
fn parenthesized_leaves_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    let root = write_fixtures("java");
    for (kind, expected) in [("literal", "OK 7976 checks"), ("field", "OK 495 checks")] {
        let directory = root.join(kind);
        let client = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/jvm_tasty_{kind}_arguments/JavaConsumer.java"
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
        assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), expected);
    }
    std::fs::remove_dir_all(root).unwrap();
}
#[test]
fn parenthesized_leaves_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixtures("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_parenthesized_leaf_arguments/run.py"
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
    assert!(stdout.contains("Parenthesized primitive leaves accepted by pinned Scala 3.9"));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
