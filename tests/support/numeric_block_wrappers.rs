use dotty::core::SourceId;
const SOURCE_ID: SourceId = SourceId::from_index(2551);
fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "NumericBlockWrappers.scala",
        SOURCE_ID,
    )
    .unwrap_or_else(|e| panic!("{e:?}\n{text}"))
}
#[test]
fn numeric_blocks_complete_nested_numeric_ascriptions() {
    for (ty, _, _) in super::if_call_arguments::TYPES {
        emit(&super::if_call_arguments::source(
            ty,
            &format!("({{{{x}}}}:{ty})"),
            false,
            0,
        ));
    }
}

fn expression(ty: &str, value: &str, elided: bool) -> String {
    if elided {
        format!("(({{{{{value}}}}}):{ty})")
    } else {
        format!("({{{{{{{{{value}}}}}}}}}:{ty})")
    }
}
#[test]
fn numeric_blocks_preserve_full_code_frames_bounds_and_deterministic_composition() {
    let mut cases = 0;
    for (ty, literals) in super::literal_sibling_arguments::LITERALS {
        for value in ["x", "seed", "this.seed"]
            .into_iter()
            .chain(literals.iter().copied())
        {
            for elided in [false, true] {
                for injected in [false, true] {
                    for style in 0..6 {
                        let source = super::if_call_arguments::source(
                            ty,
                            &expression(ty, value, elided),
                            injected,
                            style,
                        );
                        let output = emit(&source);
                        let control = emit(&super::if_call_arguments::source(
                            ty,
                            &format!("({value}:{ty})"),
                            injected,
                            style,
                        ));
                        assert_eq!(
                            super::parenthesized_leaf_arguments::code(&output),
                            super::parenthesized_leaf_arguments::code(&control),
                            "{source}"
                        );
                        let again = emit(&source);
                        for (a, b) in output.classes().iter().zip(again.classes()) {
                            assert_eq!(a.classfile_bytes(), b.classfile_bytes());
                            assert_eq!(a.tasty_bytes(), b.tasty_bytes());
                        }
                        cases += 1;
                    }
                }
            }
        }
        let source = super::if_call_arguments::source(ty, &expression(ty, "x", false), false, 0)
            .replace(
                &format!("def accept(b: {ty}): {ty} = b"),
                &format!("def accept(b: {ty}): Unit = {{}}"),
            )
            .replace(&format!("target: Target): {ty}"), "target: Target): Unit");
        emit(&source);
    }
    assert_eq!(cases, 1056);
}
#[test]
fn numeric_blocks_keep_genuine_typed_blocks_but_do_not_manufacture_alias_nodes() {
    use dotty::core::ast::TreeKind;
    use dotty_tasty::tasty::{BLOCK_TAG, DEFDEF_TAG, RawTree, TastyFile};
    for (ty, literals) in super::literal_sibling_arguments::LITERALS {
        let text = super::if_call_arguments::source(ty, &expression(ty, "x", false), false, 0);
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
            &text,
            "NumericBlockWrappers.scala",
            SOURCE_ID,
            |batch| {
                let raw = batch.classes[1].tasty_plan.plan();
                let root = batch.jvm_unit.classes[1].methods[0].body.unwrap();
                let TreeKind::Apply(call) = &raw.typed_ast.get(root).kind else {
                    panic!()
                };
                let TreeKind::Typed(cast) = raw.typed_ast.get(call.args[0]).kind else {
                    panic!()
                };
                let TreeKind::Block(block) = &raw.typed_ast.get(cast.expr).kind else {
                    panic!()
                };
                assert!(block.stats.is_empty());
                assert!(matches!(
                    raw.typed_ast.get(block.expr).kind,
                    TreeKind::Ident(_)
                ));
                let aliases: Vec<_> = raw
                    .source_ast
                    .iter()
                    .filter_map(|(id, node)| {
                        (matches!(node.kind, TreeKind::Block(_))
                            && raw.typed_bindings.typed_at(SOURCE_ID, id) == Some(block.expr))
                        .then_some(id)
                    })
                    .collect();
                assert_eq!(aliases.len(), 3);
                for id in aliases {
                    let TreeKind::Block(b) = &raw.source_ast.get(id).kind else {
                        panic!()
                    };
                    assert!(b.stats.is_empty());
                    assert_eq!(
                        raw.typed_bindings.typed_at(SOURCE_ID, b.expr),
                        Some(block.expr)
                    );
                }
            },
        )
        .unwrap();
        for value in literals {
            for elided in [false, true] {
                let output = emit(&super::if_call_arguments::source(
                    ty,
                    &expression(ty, value, elided),
                    false,
                    0,
                ));
                let control = emit(&super::if_call_arguments::source(
                    ty,
                    &format!("({value}:{ty})"),
                    false,
                    0,
                ));
                let leaf = |out: &dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts,
                            block: bool| {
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
                    let RawTree::LengthNode(cast) = &app.arguments[0] else {
                        panic!()
                    };
                    let cast = cast.decode_typed().unwrap();
                    let mut result = cast.expression;
                    if block {
                        let RawTree::LengthNode(b) = result else {
                            panic!()
                        };
                        assert_eq!(b.tag, BLOCK_TAG);
                        let b = b.decode_block().unwrap();
                        assert!(b.stats.is_empty());
                        result = b.expression;
                    }
                    let RawTree::Leaf(l) = result else { panic!() };
                    (l.tag, l.value)
                };
                assert_eq!(leaf(&output, !elided), leaf(&control, false));
            }
        }
    }
}
#[test]
fn numeric_blocks_authenticate_bindings_spans_cycles_and_statement_exclusions_read_only() {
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
        for value in ["x", "this.seed"] {
            let text = super::if_call_arguments::source(ty, &expression(ty, value, false), true, 0);
            dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
                &text,
                "NumericBlockWrappers.scala",
                SOURCE_ID,
                |batch| {
                    let raw = batch.classes[1].tasty_plan.plan();
                    let before = raw.store.checkpoint();
                    let root = batch.jvm_unit.classes[1].methods[0].body.unwrap();
                    let TreeKind::Apply(call) = &raw.typed_ast.get(root).kind else {
                        panic!()
                    };
                    let TreeKind::Typed(cast) = raw.typed_ast.get(call.args[0]).kind else {
                        panic!()
                    };
                    let TreeKind::Block(b) = &raw.typed_ast.get(cast.expr).kind else {
                        panic!()
                    };
                    let leaf = b.expr;
                    let aliases: Vec<_> = raw
                        .source_ast
                        .iter()
                        .filter_map(|(id, _)| {
                            (raw.typed_bindings.typed_at(SOURCE_ID, id) == Some(leaf)).then_some(id)
                        })
                        .collect();
                    assert_eq!(aliases.len(), 4);
                    let blocks: Vec<_> = aliases
                        .iter()
                        .copied()
                        .filter(|id| matches!(raw.source_ast.get(*id).kind, TreeKind::Block(_)))
                        .collect();
                    assert_eq!(blocks.len(), 3);
                    for id in aliases {
                        for actual in [None, Some(root)] {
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
                                matches!(error, PickleError::BodyBinding { tree, actual: found, .. }
                                if tree == id && found == actual),
                                "{error:?}"
                            );
                            assert_eq!(before, raw.store.checkpoint());
                        }
                    }
                    for mutation in 0..4 {
                        let mut ast = AstArena::<Untyped>::new();
                        for (_, node) in raw.source_ast.iter() {
                            ast.alloc(node.clone());
                        }
                        let id = blocks[0];
                        if mutation == 0 {
                            let span = ast.get(id).position.unwrap().span();
                            ast.get_mut(id).position = Some(dotty::core::SourceSpan::new(
                                SourceId::from_index(2552),
                                span,
                            ));
                        } else {
                            let TreeKind::Block(b) = &mut ast.get_mut(id).kind else {
                                panic!()
                            };
                            match mutation {
                                1 => b.expr = id,
                                2 => b.expr = *blocks.last().unwrap(),
                                3 => b.stats.push(b.expr),
                                _ => unreachable!(),
                            }
                        }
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
                        match mutation {
                            0 => assert!(
                                matches!(error, PickleError::SourceSpan { expected, actual }
                                if expected == SOURCE_ID && actual == SourceId::from_index(2552))
                            ),
                            2 => assert!(matches!(
                                error,
                                PickleError::LimitExceeded {
                                    kind: LimitKind::ExpressionDepth,
                                    ..
                                }
                            )),
                            _ => assert!(
                                matches!(error, PickleError::Unsupported { .. }),
                                "{error:?}"
                            ),
                        }
                        assert_eq!(before, raw.store.checkpoint());
                    }
                    batch.classes[1].tasty_plan.pickle().unwrap();
                },
            )
            .unwrap();
            for value in [
                "{0;x}",
                "{val local=x;local}",
                "{this.seed=x;x}",
                "return x",
                "target.accept(x)",
                "()",
                "target",
            ] {
                assert!(
                    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                        &super::if_call_arguments::source(
                            ty,
                            &expression(ty, value, false),
                            false,
                            0
                        ),
                        "Bounds.scala",
                        SOURCE_ID
                    )
                    .is_err(),
                    "{ty}/{value}"
                );
            }
        }
    }
}

// Derive only leaf ascriptions in the frozen sibling-call fixture; keep its
// state, mixed-width calls, control flow and independent client expectations.
fn fixture_source() -> String {
    let mut counts = [0; 5];
    let mut calls = 0;
    let result = include_str!("../fixtures/jvm_tasty_ascribed_arguments/AscribedArguments.scala")
        .lines()
        .map(|line| {
            let Some(start) = line.find("target.").or_else(|| line.find("inner.")) else {
                return line.to_owned();
            };
            calls += 1;
            let first = start + line[start..].find('(').unwrap();
            let mut cursor = 0;
            let mut result = String::new();
            for (offset, _) in line[first + 1..].match_indices('(') {
                let begin = first + 2 + offset;
                let Some(colon) = line[begin..].find(':').map(|i| begin + i) else {
                    continue;
                };
                let value = &line[begin..colon];
                if value.is_empty()
                    || !value
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"_.+-".contains(&c))
                {
                    continue;
                }
                let Some(index) = ["Int)", "Boolean)", "Long)", "Float)", "Double)"]
                    .iter()
                    .position(|suffix| line[colon + 1..].starts_with(suffix))
                else {
                    continue;
                };
                result.push_str(&line[cursor..begin]);
                result.push_str("{{");
                result.push_str(value);
                result.push_str("}}");
                cursor = colon;
                counts[index] += 1;
            }
            result.push_str(&line[cursor..]);
            result
        })
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    assert_eq!(calls, 104);
    assert_eq!(counts, [73, 151, 37, 26, 37]);
    result
}
fn write_fixture(label: &str) -> std::path::PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "dotty-numeric-block-wrappers-{label}-{}",
        std::process::id()
    ));
    let output = emit(&fixture_source());
    std::fs::create_dir_all(directory.join("example")).unwrap();
    assert_eq!(output.classes().len(), 3);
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
fn numeric_blocks_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    let directory = write_fixture("java");
    let compiled = std::process::Command::new("javac")
        .args(["--release", "21", "-cp"])
        .arg(&directory)
        .arg("-d")
        .arg(&directory)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_if_arguments/JavaConsumer.java"
        ))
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
        "OK 73212 checks"
    );
    std::fs::remove_dir_all(directory).unwrap();
}
#[test]
fn numeric_blocks_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_numeric_block_wrappers/run.py"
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
    assert!(stdout.contains("Numeric block wrappers accepted by pinned Scala 3.9"));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
