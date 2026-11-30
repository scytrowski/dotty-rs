use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Command;

use dotty_core::ast::*;
use dotty_core::*;
use dotty_lexer::ContextualScanner;
use dotty_namer::{NamingOutcome, SourceParseStatus, name_compilation_unit_with_diagnostics};
use dotty_parser::parse_compilation_unit;
use dotty_tasty::tasty::*;
use dotty_tasty_pickler::*;
use dotty_typer::SourceTyper;

#[derive(Clone, Default)]
struct Bindings(
    HashMap<(SourceId, TreeId<Untyped>), TreeId<Typed>>,
    HashMap<(SourceId, SymbolId), Vec<LocalValueBinding>>,
    Vec<SymbolId>,
);

impl SourceTypedBindings for Bindings {
    fn typed_at(&self, source: SourceId, tree: TreeId<Untyped>) -> Option<TreeId<Typed>> {
        self.0.get(&(source, tree)).copied()
    }

    fn planned_class_symbols(&self) -> &[SymbolId] {
        &self.2
    }

    fn local_value_bindings(&self, source: SourceId, method: SymbolId) -> Vec<LocalValueBinding> {
        self.1.get(&(source, method)).cloned().unwrap_or_default()
    }
}

#[derive(Clone, Copy)]
enum TestCorruption {
    LiteralMethod(&'static str),
    ShadowedFieldTarget {
        method: &'static str,
        field_reader: &'static str,
        identifier: &'static str,
    },
    ImmutableFieldAssignmentTarget {
        method: &'static str,
        field_reader: &'static str,
    },
    ParenthesizedUnitCycle {
        method: &'static str,
    },
}

fn with_frontend<R>(
    source_text: &str,
    f: impl FnOnce(
        &AstArena<Untyped>,
        SourceId,
        &SourceSemanticIndex,
        &Definitions,
        &mut SourceTyper<'_>,
    ) -> R,
) -> R {
    let source = SourceId::from_index(1390);
    let scanner = ContextualScanner::new(source_text).unwrap();
    assert!(scanner.diagnostics().is_empty());
    let mut store = SemanticStore::new();
    let definitions = Definitions::bootstrap(&mut store);
    let parsed = parse_compilation_unit(
        SourceText::new(source_text).unwrap(),
        source,
        scanner,
        &mut store.names,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let mut packages = Packages::new();
    let index = match name_compilation_unit_with_diagnostics(
        &parsed.ast,
        parsed.root,
        source,
        "ClassStatePlan.scala",
        SourceParseStatus::Clean,
        &mut store,
        &mut packages,
    )
    .unwrap()
    {
        NamingOutcome::Named { index, diagnostics } => {
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            index
        }
        NamingOutcome::Rejected { diagnostics } => panic!("namer rejected source: {diagnostics:?}"),
    };
    let mut typer = SourceTyper::new(
        &parsed.ast,
        source,
        &index,
        &mut store,
        definitions,
        &packages,
    );
    f(&parsed.ast, source, &index, &definitions, &mut typer)
}

fn name_of(ast: &AstArena<Untyped>, tree: TreeId<Untyped>, typer: &SourceTyper<'_>) -> String {
    let name = match &ast.get(tree).kind {
        TreeKind::TypeDef(definition) => definition.name.as_name(),
        TreeKind::ValDef(definition) => definition.name.as_name(),
        TreeKind::DefDef(definition) => definition.name.as_name(),
        _ => panic!("expected named declaration"),
    };
    typer.store().names.resolve(name.text()).to_owned()
}

fn symbol_for_tree(
    source: SourceId,
    index: &SourceSemanticIndex,
    tree: TreeId<Untyped>,
) -> SymbolId {
    index
        .symbol_at(source, tree)
        .expect("canonical source symbol")
}

fn class_tree_for(
    ast: &AstArena<Untyped>,
    source: SourceId,
    index: &SourceSemanticIndex,
    class: SymbolId,
) -> TreeId<Untyped> {
    ast.iter()
        .find_map(|(tree, node)| {
            (index.symbol_at(source, tree) == Some(class)
                && matches!(node.kind, TreeKind::TypeDef(_)))
            .then_some(tree)
        })
        .expect("class source tree")
}

fn clone_typed_ast(ast: &AstArena<Typed>) -> AstArena<Typed> {
    let mut cloned = AstArena::new();
    for (_, tree) in ast.iter() {
        cloned.alloc(tree.clone());
    }
    cloned
}

fn clone_untyped_ast(ast: &AstArena<Untyped>) -> AstArena<Untyped> {
    let mut cloned = AstArena::new();
    for (_, tree) in ast.iter() {
        cloned.alloc(tree.clone());
    }
    cloned
}

fn raw_tree_tag(tree: &RawTree<'_>) -> u8 {
    match tree {
        RawTree::Leaf(term) => term.tag,
        RawTree::Ast { tag, .. } | RawTree::NatAst { tag, .. } => *tag,
        RawTree::LengthNode(node) => node.tag,
    }
}

fn class_state_plan<'a>(
    ast: &'a AstArena<Untyped>,
    source: SourceId,
    index: &'a SourceSemanticIndex,
    _definitions: &'a Definitions,
    typer: &'a mut SourceTyper<'_>,
    class_name: &str,
    source_name: &str,
) -> (
    SymbolId,
    Vec<ClassMemberPicklePlan>,
    PrimaryConstructorInputPlan,
    Bindings,
) {
    let (class_tree, class) = ast
        .iter()
        .find_map(|(tree, node)| {
            let TreeKind::TypeDef(definition) = &node.kind else {
                return None;
            };
            let symbol = index.symbol_at(source, tree)?;
            (typer
                .store()
                .names
                .resolve(definition.name.as_name().text())
                == class_name)
                .then_some((tree, symbol))
        })
        .expect("class tree and symbol");
    typer.complete_symbol(class).unwrap();
    let TreeKind::TypeDef(class_definition) = &ast.get(class_tree).kind else {
        unreachable!()
    };
    let TreeKind::Template(template) = &ast.get(class_definition.rhs).kind else {
        unreachable!()
    };
    let constructor_tree = template.constructor;
    let constructor = symbol_for_tree(source, index, constructor_tree);
    typer.complete_symbol(constructor).unwrap();
    let TreeKind::DefDef(constructor_def) = &ast.get(constructor_tree).kind else {
        unreachable!()
    };
    let parameter_clauses = constructor_def
        .value_param_clauses
        .iter()
        .map(|clause| {
            clause
                .iter()
                .map(|&tree| {
                    index
                        .derived_symbol_at(constructor, source, tree)
                        .expect("constructor-owned parameter symbol")
                })
                .collect()
        })
        .collect::<Vec<Vec<SymbolId>>>();
    let constructor = PrimaryConstructorInputPlan {
        symbol: constructor,
        source_tree: constructor_tree,
        parameter_clauses,
    };
    let mut bindings = Bindings::default();
    let mut members = Vec::with_capacity(template.body.len());
    for &tree in &template.body {
        match &ast.get(tree).kind {
            TreeKind::ValDef(definition) => {
                let symbol = symbol_for_tree(source, index, tree);
                typer.complete_symbol(symbol).unwrap();
                let SymbolInfo::Complete(ty) = typer.store().symbols.get(symbol).info else {
                    panic!("field type completes")
                };
                let rhs = definition.rhs.expect("supported field has initializer");
                let context = typer.field_initializer_context_for(symbol).unwrap();
                let typed = typer.type_expression_expected(rhs, context, ty).unwrap();
                bindings.0.insert((source, rhs), typed);
                members.push(ClassMemberPicklePlan::Field(ClassFieldPicklePlan {
                    symbol,
                    source_tree: tree,
                    typed_initializer: typed,
                    declared_type: ty,
                }));
            }
            TreeKind::DefDef(_) => {
                let symbol = symbol_for_tree(source, index, tree);
                typer.complete_symbol(symbol).unwrap();
                members.push(ClassMemberPicklePlan::Method {
                    symbol,
                    source_tree: tree,
                });
            }
            _ => panic!("unsupported member {}", name_of(ast, tree, typer)),
        }
    }
    for (source_tree, _) in ast.iter() {
        if let Some(typed) = typer.source_typed_index().get(source, source_tree) {
            bindings.0.insert((source, source_tree), typed);
        }
    }
    let _ = source_name;
    bindings.2 = ast
        .iter()
        .filter_map(|(tree, node)| {
            matches!(node.kind, TreeKind::TypeDef(_))
                .then(|| index.symbol_at(source, tree))
                .flatten()
        })
        .collect();
    (class, members, constructor, bindings)
}

fn with_mutable_frontend<R>(
    source_text: &str,
    class_name: &str,
    source_name: &str,
    f: impl FnOnce(
        &mut SemanticStore,
        &AstArena<Untyped>,
        SourceId,
        &SourceSemanticIndex,
        &Definitions,
        &AstArena<Typed>,
        SymbolId,
        Vec<ClassMemberPicklePlan>,
        PrimaryConstructorInputPlan,
        Bindings,
    ) -> R,
) -> R {
    let source = SourceId::from_index(1390);
    let scanner = ContextualScanner::new(source_text).unwrap();
    assert!(scanner.diagnostics().is_empty());
    let mut store = SemanticStore::new();
    let definitions = Definitions::bootstrap(&mut store);
    let parsed = parse_compilation_unit(
        SourceText::new(source_text).unwrap(),
        source,
        scanner,
        &mut store.names,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let mut packages = Packages::new();
    let index = match name_compilation_unit_with_diagnostics(
        &parsed.ast,
        parsed.root,
        source,
        source_name,
        SourceParseStatus::Clean,
        &mut store,
        &mut packages,
    )
    .unwrap()
    {
        NamingOutcome::Named { index, diagnostics } => {
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            index
        }
        NamingOutcome::Rejected { diagnostics } => panic!("namer rejected source: {diagnostics:?}"),
    };
    let (class, members, constructor, bindings, typed_ast) = {
        let mut typer = SourceTyper::new(
            &parsed.ast,
            source,
            &index,
            &mut store,
            definitions,
            &packages,
        );
        let (class, members, constructor, bindings) = class_state_plan(
            &parsed.ast,
            source,
            &index,
            &definitions,
            &mut typer,
            class_name,
            source_name,
        );
        let typed_ast = clone_typed_ast(typer.typed_ast());
        (class, members, constructor, bindings, typed_ast)
    };
    f(
        &mut store,
        &parsed.ast,
        source,
        &index,
        &definitions,
        &typed_ast,
        class,
        members,
        constructor,
        bindings,
    )
}

#[test]
fn source_typer_counter_and_private_values_satisfy_the_read_only_plan() {
    let counter = "package example\nclass Counter(start: Int):\n  private var current: Int = start\n  def get(): Int = current\n  def set(value: Int): Unit = current = value\n  def increment(): Int =\n    current = current + 1\n    current\n";
    with_frontend(counter, |ast, source, index, definitions, typer| {
        let (class, members, constructor, bindings) = class_state_plan(
            ast,
            source,
            index,
            definitions,
            typer,
            "Counter",
            "Counter.scala",
        );
        let plan = ClassStatePicklePlan {
            store: typer.store(),
            definitions,
            source_ast: ast,
            typed_ast: typer.typed_ast(),
            source_index: index,
            typed_bindings: &bindings,
            source: SourceMetadata {
                id: source,
                name: "Counter.scala".into(),
            },
            class,
            class_tree: ast
                .iter()
                .find_map(|(tree, _)| {
                    (index.symbol_at(source, tree) == Some(class)
                        && matches!(ast.get(tree).kind, TreeKind::TypeDef(_)))
                    .then_some(tree)
                })
                .unwrap(),
            constructor,
            members: &members,
        };
        assert!(matches!(
            plan.validate_with_limits(ValidationLimits {
                max_items: 0,
                ..ValidationLimits::default()
            }),
            Err(PickleError::LimitExceeded {
                kind: LimitKind::Items,
                ..
            })
        ));
        let validated = plan.validate().unwrap();
        assert_eq!(validated.plan().class, class);
        assert!(matches!(members[0], ClassMemberPicklePlan::Field(_)));
    });

    let private_values = "package example\nclass PrivateValues:\n  private val seed: Int = 42\n  private val enabled: Boolean = true\n";
    with_frontend(private_values, |ast, source, index, definitions, typer| {
        let (class, members, constructor, bindings) = class_state_plan(
            ast,
            source,
            index,
            definitions,
            typer,
            "PrivateValues",
            "PrivateValues.scala",
        );
        let class_tree = ast
            .iter()
            .find_map(|(tree, node)| {
                (index.symbol_at(source, tree) == Some(class)
                    && matches!(node.kind, TreeKind::TypeDef(_)))
                .then_some(tree)
            })
            .unwrap();
        ClassStatePicklePlan {
            store: typer.store(),
            definitions,
            source_ast: ast,
            typed_ast: typer.typed_ast(),
            source_index: index,
            typed_bindings: &bindings,
            source: SourceMetadata {
                id: source,
                name: "PrivateValues.scala".into(),
            },
            class,
            class_tree,
            constructor,
            members: &members,
        }
        .validate()
        .unwrap();
    });

    let box_source = "package example\nclass Box(start: Int)\n";
    with_frontend(box_source, |ast, source, index, definitions, typer| {
        let (class, members, constructor, bindings) =
            class_state_plan(ast, source, index, definitions, typer, "Box", "Box.scala");
        let class_tree = ast
            .iter()
            .find_map(|(tree, node)| {
                (index.symbol_at(source, tree) == Some(class)
                    && matches!(node.kind, TreeKind::TypeDef(_)))
                .then_some(tree)
            })
            .unwrap();
        assert!(members.is_empty());
        ClassStatePicklePlan {
            store: typer.store(),
            definitions,
            source_ast: ast,
            typed_ast: typer.typed_ast(),
            source_index: index,
            typed_bindings: &bindings,
            source: SourceMetadata {
                id: source,
                name: "Box.scala".into(),
            },
            class,
            class_tree,
            constructor,
            members: &members,
        }
        .validate()
        .unwrap();
    })
}

#[test]
fn counter_constructor_parameter_initializes_its_own_mutable_field() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let source =
        std::fs::read_to_string(root.join("tests/fixtures/tasty_pickler/Counter.scala")).unwrap();
    let output = emit_class_state_source(&source, "Counter", "Counter.scala", None)
        .expect("Counter's constructor parameter should initialize its field");
    let repeated = emit_class_state_source(&source, "Counter", "Counter.scala", None)
        .expect("a fresh compiler session should emit Counter");
    assert_eq!(output.bytes(), repeated.bytes());

    let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
    let addresses = file.ast_address_index().unwrap();
    let class = output.declarations()[0].symbol;
    let name = |declaration: &SkeletonDeclaration| {
        let raw = addresses.get(declaration.address).unwrap();
        match raw.tag {
            PARAM_TAG => file
                .render_name(raw.decode_parameter().unwrap().name())
                .unwrap(),
            DEFDEF_TAG => file
                .render_name(raw.decode_defdef_body().unwrap().name)
                .unwrap(),
            VALDEF_TAG => match raw.decode_definition_body().unwrap() {
                DefinitionBody::ValDef { name, .. } => file.render_name(name).unwrap(),
                _ => unreachable!(),
            },
            _ => String::new(),
        }
    };
    let constructor = output
        .declarations()
        .iter()
        .find(|declaration| declaration.owner == class && name(declaration) == "<init>")
        .expect("class-owned constructor declaration");
    let template_parameter = output
        .declarations()
        .iter()
        .find(|declaration| {
            declaration.owner == class
                && addresses.get(declaration.address).unwrap().tag == PARAM_TAG
                && name(declaration) == "start"
        })
        .expect("class-owned template parameter");
    let constructor_parameter = output
        .declarations()
        .iter()
        .find(|declaration| {
            declaration.owner == constructor.symbol
                && addresses.get(declaration.address).unwrap().tag == PARAM_TAG
                && name(declaration) == "start"
        })
        .expect("constructor-owned signature parameter");
    assert_ne!(template_parameter.symbol, constructor_parameter.symbol);

    let constructor_node = addresses.get(constructor.address).unwrap();
    let constructor_body = constructor_node.decode_defdef_body().unwrap();
    assert_eq!(constructor_body.parameters().count(), 1);
    assert_eq!(
        file.render_name(constructor_body.parameters().next().unwrap().name())
            .unwrap(),
        "start"
    );
    assert!(constructor_body.rhs.is_none());

    let field = output
        .declarations()
        .iter()
        .find(|declaration| declaration.owner == class && name(declaration) == "current")
        .expect("class-owned current field");
    let field_body = addresses
        .get(field.address)
        .unwrap()
        .decode_definition_body()
        .unwrap();
    let DefinitionBody::ValDef {
        rhs: Some(rhs),
        tail,
        ..
    } = field_body
    else {
        panic!("current field should retain its initializer")
    };
    assert!(
        tail.iter()
            .any(|modifier| matches!(modifier, DefinitionTail::Modifier(PRIVATE_TAG)))
    );
    assert!(
        tail.iter()
            .any(|modifier| matches!(modifier, DefinitionTail::Modifier(MUTABLE_TAG)))
    );
    let RawTree::Leaf(SimpleTerm {
        tag: TERMREFDIRECT_TAG,
        value: TermValue::AstRef(reference),
        ..
    }) = rhs
    else {
        panic!("current initializer should directly reference constructor parameter")
    };
    assert_eq!(reference, constructor_parameter.address);

    let method_names = output
        .declarations()
        .iter()
        .filter(|declaration| declaration.owner == class)
        .filter_map(|declaration| {
            let body = addresses
                .get(declaration.address)?
                .decode_defdef_body()
                .ok()?;
            Some((file.render_name(body.name).ok()?, *declaration, body))
        })
        .filter(|(name, _, _)| name != "<init>")
        .collect::<Vec<_>>();
    assert_eq!(
        method_names
            .iter()
            .map(|(name, _, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["get", "set", "increment"]
    );
    for (_, method, body) in &method_names {
        assert!(body.rhs.is_some(), "source method body must be emitted");
        assert!(
            output.body(method.symbol).is_some(),
            "pickled method body must retain the frontend's typed root"
        );
    }
    assert_eq!(file.encode_validated().unwrap(), output.bytes());

    if std::env::var_os("RUN_SCALA_ORACLE").is_some() {
        let candidate = root.join("target/issue-1396/generated/example/Counter.tasty");
        std::fs::create_dir_all(candidate.parent().unwrap()).unwrap();
        std::fs::write(&candidate, output.bytes()).unwrap();
        let result = Command::new("python3")
            .arg(root.join("tools/tasty-pickler-oracle/run.py"))
            .arg("verify")
            .arg(&candidate)
            .arg("--runtime")
            .env("TMPDIR", root.join("target/issue-1396/tmp"))
            .status()
            .expect("start the pinned Scala 3.9 Counter interoperability gate");
        assert!(result.success(), "Counter -from-tasty gate failed");
    }
}

#[test]
fn malformed_constructor_contract_never_publishes_class_state_output() {
    let source_text =
        "package example\nclass Counter(start: Int):\n  private var current: Int = start\n";
    with_mutable_frontend(
        source_text,
        "Counter",
        "Counter.scala",
        |store,
         ast,
         source,
         index,
         definitions,
         typed_ast,
         class,
         members,
         constructor,
         bindings| {
            let class_tree = class_tree_for(ast, source, index, class);
            let TreeKind::DefDef(constructor_definition) = &ast.get(constructor.source_tree).kind
            else {
                unreachable!()
            };
            let parameter_tree = constructor_definition.value_param_clauses[0][0];
            let template_parameter = index.symbol_at(source, parameter_tree).unwrap();
            let constructor_parameter = constructor.parameter_clauses[0][0];
            let emit = |store: &SemanticStore| {
                ClassStatePicklePlan {
                    store,
                    definitions,
                    source_ast: ast,
                    typed_ast,
                    source_index: index,
                    typed_bindings: &bindings,
                    source: SourceMetadata {
                        id: source,
                        name: "Counter.scala".into(),
                    },
                    class,
                    class_tree,
                    constructor: constructor.clone(),
                    members: &members,
                }
                .validate()
                .and_then(|validated| validated.pickle())
            };

            emit(store).unwrap_or_else(|error| panic!("valid control should emit: {error:?}"));

            let scope_id = index.scope_of(constructor.symbol).unwrap();
            let original_scope = std::mem::replace(
                store.scopes.get_mut(scope_id),
                Scope::new(Some(constructor.symbol)),
            );
            assert!(
                matches!(emit(store), Err(PickleError::ScopeMembers { owner }) if owner == constructor.symbol)
            );
            *store.scopes.get_mut(scope_id) = original_scope;

            let foreign_source = SourceId::from_index(1391);
            for parameter in [template_parameter, constructor_parameter] {
                let original_position = store.symbols.get(parameter).position.unwrap();
                store.symbols.get_mut(parameter).position =
                    Some(SourceSpan::new(foreign_source, original_position.span()));
                assert!(
                    matches!(emit(store), Err(PickleError::SourceSpan { expected, actual }) if expected == source && actual == foreign_source)
                );
                store.symbols.get_mut(parameter).position = Some(original_position);
            }

            let original_info = store.symbols.get(template_parameter).info;
            store.symbols.get_mut(template_parameter).info =
                SymbolInfo::Complete(definitions.boolean);
            assert!(matches!(
                emit(store),
                Err(PickleError::UnsupportedTypeReference { ty }) if ty == definitions.boolean
            ));
            store.symbols.get_mut(template_parameter).info = original_info;
        },
    );
}

fn private_fields_output() -> (PickledTasty, SymbolId, Vec<SymbolId>, TreeId<Typed>) {
    let source_text = "package example\nclass PrivateFields:\n  private val seed: Int = 42\n  private val enabled: Boolean = true\n  private var counter: Int = 0\n  def constant(): Int = 1\n";
    with_frontend(source_text, |ast, source, index, definitions, typer| {
        let (class, members, constructor, mut bindings) = class_state_plan(
            ast,
            source,
            index,
            definitions,
            typer,
            "PrivateFields",
            "PrivateFields.scala",
        );
        let ClassMemberPicklePlan::Method {
            symbol: method,
            source_tree: method_tree,
        } = members[3]
        else {
            unreachable!()
        };
        let TreeKind::DefDef(method_definition) = &ast.get(method_tree).kind else {
            unreachable!()
        };
        let method_rhs = method_definition.rhs.unwrap();
        let method_context = typer.expression_context_for(method).unwrap();
        let typed_method_rhs = typer
            .type_expression_expected(method_rhs, method_context, definitions.int)
            .unwrap();
        bindings.0.insert((source, method_rhs), typed_method_rhs);
        let class_tree = class_tree_for(ast, source, index, class);
        let output = ClassStatePicklePlan {
            store: typer.store(),
            definitions,
            source_ast: ast,
            typed_ast: typer.typed_ast(),
            source_index: index,
            typed_bindings: &bindings,
            source: SourceMetadata {
                id: source,
                name: "PrivateFields.scala".into(),
            },
            class,
            class_tree,
            constructor,
            members: &members,
        }
        .validate()
        .unwrap()
        .pickle()
        .unwrap();

        let method_source_tree = match members[3] {
            ClassMemberPicklePlan::Method { source_tree, .. } => source_tree,
            _ => unreachable!(),
        };
        let method_body = match &ast.get(method_source_tree).kind {
            TreeKind::DefDef(definition) => definition.rhs.unwrap(),
            _ => unreachable!(),
        };
        let method_body = bindings.typed_at(source, method_body).unwrap();
        (
            output,
            class,
            members
                .iter()
                .map(|member| match member {
                    ClassMemberPicklePlan::Field(field) => field.symbol,
                    ClassMemberPicklePlan::Method { symbol, .. } => *symbol,
                })
                .collect(),
            method_body,
        )
    })
}

fn emit_class_state_source(
    source_text: &str,
    class_name: &str,
    source_name: &str,
    corruption: Option<TestCorruption>,
) -> Result<PickledTasty, PickleError> {
    match emit_class_state_source_internal(source_text, class_name, source_name, corruption, false)?
    {
        ClassStateEmission::Complete(output) => Ok(output),
        ClassStateEmission::Skeleton(_) => unreachable!(),
    }
}

fn emit_class_state_signature_source(
    source_text: &str,
    class_name: &str,
    source_name: &str,
) -> Result<DeclarationSkeleton, PickleError> {
    match emit_class_state_source_internal(source_text, class_name, source_name, None, true)? {
        ClassStateEmission::Skeleton(output) => Ok(output),
        ClassStateEmission::Complete(_) => unreachable!(),
    }
}

enum ClassStateEmission {
    Complete(PickledTasty),
    Skeleton(DeclarationSkeleton),
}

fn emit_class_state_source_internal(
    source_text: &str,
    class_name: &str,
    source_name: &str,
    corruption: Option<TestCorruption>,
    signature_only: bool,
) -> Result<ClassStateEmission, PickleError> {
    with_frontend(source_text, |ast, source, index, definitions, typer| {
        let (class, members, constructor, mut bindings) = class_state_plan(
            ast,
            source,
            index,
            definitions,
            typer,
            class_name,
            source_name,
        );
        for member in &members {
            let ClassMemberPicklePlan::Method {
                symbol,
                source_tree,
            } = member
            else {
                continue;
            };
            let TreeKind::DefDef(definition) = &ast.get(*source_tree).kind else {
                unreachable!()
            };
            let rhs = definition.rhs.expect("test methods have bodies");
            let context = typer.expression_context_for(*symbol).unwrap();
            let SymbolInfo::Complete(signature) = typer.store().symbols.get(*symbol).info else {
                panic!("test method has a complete signature")
            };
            let result_type = match typer.store().types.try_get(signature) {
                Some(Type::Method(signature)) => signature.result,
                _ => signature,
            };
            let typed = typer
                .type_expression_expected(rhs, context, result_type)
                .unwrap();
            bindings.0.insert((source, rhs), typed);
            let locals =
                ast.iter()
                    .filter_map(|(source_tree, tree)| {
                        matches!(tree.kind, TreeKind::ValDef(_))
                            .then(|| {
                                typer
                                    .typed_local_binding_at(source, source_tree)
                                    .map(|binding| (source_tree, binding))
                            })
                            .flatten()
                    })
                    .filter_map(|(source_tree, binding)| {
                        (typer.store().symbols.get(binding.symbol()).owner == Some(*symbol))
                            .then_some(LocalValueBinding {
                                source_tree,
                                symbol: binding.symbol(),
                                typed_declaration: binding.declaration(),
                                scope: binding.scope(),
                            })
                    })
                    .collect();
            bindings.1.insert((source, *symbol), locals);
        }
        for (source_tree, _) in ast.iter() {
            if let Some(typed) = typer.source_typed_index().get(source, source_tree) {
                bindings.0.insert((source, source_tree), typed);
            }
        }

        let mut typed_ast = clone_typed_ast(typer.typed_ast());
        let mut source_ast = clone_untyped_ast(ast);
        if let Some(corruption) = corruption {
            let (name, field_type) = match corruption {
                TestCorruption::LiteralMethod(name) => (name, None),
                TestCorruption::ParenthesizedUnitCycle { method } => (method, None),
                TestCorruption::ShadowedFieldTarget {
                    method,
                    field_reader,
                    identifier: _,
                }
                | TestCorruption::ImmutableFieldAssignmentTarget {
                    method,
                    field_reader,
                } => {
                    let reader = members
                        .iter()
                        .find_map(|member| {
                            let ClassMemberPicklePlan::Method {
                                symbol,
                                source_tree,
                            } = member
                            else {
                                return None;
                            };
                            (name_of(ast, *source_tree, typer) == field_reader)
                                .then_some((*symbol, *source_tree))
                        })
                        .expect("field reader method exists");
                    let TreeKind::DefDef(reader_def) = &ast.get(reader.1).kind else {
                        unreachable!()
                    };
                    let reader_rhs = reader_def.rhs.expect("reader has a body");
                    let reader_typed = bindings.typed_at(source, reader_rhs).unwrap();
                    (method, Some(typer.typed_ast().get(reader_typed).ty))
                }
            };
            let method = members.iter().find_map(|member| {
                let ClassMemberPicklePlan::Method {
                    symbol,
                    source_tree,
                } = member
                else {
                    return None;
                };
                (name_of(ast, *source_tree, typer) == name).then_some(*symbol)
            });
            let method = method.expect("corruption target exists");
            let ClassMemberPicklePlan::Method { source_tree, .. } = members
                .iter()
                .find(|member| matches!(member, ClassMemberPicklePlan::Method { symbol, .. } if *symbol == method))
                .copied()
                .unwrap()
            else {
                unreachable!()
            };
            let TreeKind::DefDef(definition) = &ast.get(source_tree).kind else {
                unreachable!()
            };
            let rhs = definition.rhs.unwrap();
            let typed_root = bindings.typed_at(source, rhs).unwrap();
            match corruption {
                TestCorruption::LiteralMethod(_) => {
                    let forged = typed_ast.get_mut(typed_root);
                    let TreeKind::Literal(literal) = &mut forged.kind else {
                        panic!("test corruption expects a literal body")
                    };
                    literal.value = Constant::Int(42);
                }
                TestCorruption::ShadowedFieldTarget { identifier, .. } => {
                    let source_rhs = definition.rhs.unwrap();
                    let local_or_parameter = match &ast.get(source_rhs).kind {
                        TreeKind::Block(block) => {
                            let TreeKind::Ident(ident) = ast.get(block.expr).kind else {
                                panic!("shadowed local body ends in an identifier")
                            };
                            assert_eq!(typer.store().names.resolve(ident.name.text()), identifier);
                            bindings.typed_at(source, block.expr).unwrap()
                        }
                        TreeKind::Ident(ident) => {
                            assert_eq!(typer.store().names.resolve(ident.name.text()), identifier);
                            typed_root
                        }
                        _ => panic!("shadowed method body has an identifier"),
                    };
                    typed_ast.get_mut(local_or_parameter).ty = field_type.unwrap();
                }
                TestCorruption::ImmutableFieldAssignmentTarget { .. } => {
                    let TreeKind::Assign(assignment) = &typed_ast.get(typed_root).kind else {
                        panic!("assignment corruption target must be an Assign")
                    };
                    let lhs = assignment.lhs;
                    typed_ast.get_mut(lhs).ty = field_type.unwrap();
                }
                TestCorruption::ParenthesizedUnitCycle { .. } => {
                    let TreeKind::PhaseSpecific(UntypedNode::Parens(parens)) =
                        &mut source_ast.get_mut(rhs).kind
                    else {
                        panic!("cycle corruption target must be parenthesized")
                    };
                    parens.inner = rhs;
                }
            }
        }

        let class_tree = class_tree_for(ast, source, index, class);
        let plan = ClassStatePicklePlan {
            store: typer.store(),
            definitions,
            source_ast: &source_ast,
            typed_ast: &typed_ast,
            source_index: index,
            typed_bindings: &bindings,
            source: SourceMetadata {
                id: source,
                name: source_name.into(),
            },
            class,
            class_tree,
            constructor,
            members: &members,
        };
        let validated = plan.validate()?;
        if signature_only {
            Ok(ClassStateEmission::Skeleton(
                validated.method_signature_skeleton()?,
            ))
        } else {
            Ok(ClassStateEmission::Complete(validated.pickle()?))
        }
    })
}

#[test]
fn validated_private_fields_emit_source_ordered_valdefs_and_preserve_methods() {
    let (output, class, members, method_body) = private_fields_output();
    let (other_session, _, _, _) = private_fields_output();
    assert_eq!(output.bytes(), other_session.bytes());
    assert_eq!(output.intended_tasty_path(), "example/PrivateFields.tasty");
    assert_eq!(output.declarations().len(), 6);
    assert_eq!(
        output.body(output.declarations()[5].symbol),
        Some(method_body)
    );
    assert_eq!(
        output.declarations()[2..]
            .iter()
            .map(|declaration| declaration.symbol)
            .collect::<Vec<_>>(),
        members
    );

    let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
    let index = file.ast_address_index().unwrap();
    let fields = output.declarations()[2..5]
        .iter()
        .map(|declaration| {
            assert_eq!(declaration.owner, class);
            index
                .get(declaration.address)
                .unwrap()
                .decode_definition_body()
                .unwrap()
        })
        .collect::<Vec<_>>();
    let expected = [
        (
            "seed",
            IDENTTPT_TAG,
            INTCONST_TAG,
            vec![PRIVATE_TAG, LOCAL_TAG],
        ),
        (
            "enabled",
            IDENTTPT_TAG,
            TRUECONST_TAG,
            vec![PRIVATE_TAG, LOCAL_TAG],
        ),
        (
            "counter",
            IDENTTPT_TAG,
            INTCONST_TAG,
            vec![PRIVATE_TAG, LOCAL_TAG, MUTABLE_TAG],
        ),
    ];
    for (field, (name, type_tag, rhs_tag, modifiers)) in fields.iter().zip(expected) {
        let DefinitionBody::ValDef {
            name: name_ref,
            type_tree,
            rhs,
            tail,
        } = field
        else {
            panic!("class field is a VALDEF")
        };
        assert_eq!(file.render_name(*name_ref).unwrap(), name);
        assert_eq!(raw_tree_tag(type_tree), type_tag);
        assert_eq!(raw_tree_tag(rhs.as_ref().unwrap()), rhs_tag);
        assert_eq!(
            tail.iter()
                .map(|modifier| match modifier {
                    DefinitionTail::Modifier(tag) => *tag,
                    _ => panic!("field has only plain modifiers"),
                })
                .collect::<Vec<_>>(),
            modifiers
        );
    }
    let method = output.declarations()[5];
    let method = index
        .get(method.address)
        .unwrap()
        .decode_defdef_body()
        .unwrap();
    assert_eq!(file.render_name(method.name).unwrap(), "constant");
    assert_eq!(method.clauses().collect::<Vec<_>>(), [EMPTYCLAUSE_TAG]);
    assert_eq!(raw_tree_tag(&method.rhs.unwrap()), INTCONST_TAG);
}

#[test]
fn class_state_reuses_canonical_parameter_and_forward_method_validation() {
    let parameterized = "package example\nclass Parameterized:\n  private val seed: Int = 1\n  def identity(value: Int): Int = value\n";
    let output =
        emit_class_state_source(parameterized, "Parameterized", "Parameterized.scala", None)
            .unwrap();
    assert_eq!(output.intended_tasty_path(), "example/Parameterized.tasty");
    assert_eq!(output.declarations().len(), 5);

    let references = "package example\nclass References:\n  private val seed: Int = 1\n  def first: Int = second\n  def second: Int = 2\n";
    let output =
        emit_class_state_source(references, "References", "References.scala", None).unwrap();
    let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
    let methods = output.declarations()[3..]
        .iter()
        .map(|declaration| {
            file.ast_address_index()
                .unwrap()
                .get(declaration.address)
                .unwrap()
                .decode_defdef_body()
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(methods.len(), 2);
    assert_eq!(raw_tree_tag(methods[0].rhs.as_ref().unwrap()), SELECT_TAG);
}

#[test]
fn mixed_counter_int_method_signatures_project_ordered_params_without_bodies() {
    let first = "package example\nclass Counter(start: Int):\n  private var current: Int = start\n  def get(): Int = current\n  def set(value: Int): Unit = current = value\nclass Pair(first: Counter, second: Counter):\n  private val left: Counter = first\n  private val right: Counter = second\n  def leftValue(): Int = left.get()\n  def rightValue(): Int = right.get()\nclass PairFactory:\n  def wrapAndCreate(existing: Counter, seed: Int): Pair =\n    new Pair(existing, new Counter(seed))\n";
    let reverse = "package demo\nclass PairFactory:\n  def createAndWrap(prior: Counter, initial: Int): Pair =\n    new Pair(new Counter(initial), prior)\nclass Pair(first: Counter, second: Counter):\n  private val left: Counter = first\n  private val right: Counter = second\nclass Counter(start: Int):\n  private var current: Int = start\n";

    for (source, method_name, parameter_names, parameter_types) in [
        (
            first,
            "wrapAndCreate",
            ["existing", "seed"],
            ["Counter", "Int"],
        ),
        (
            reverse,
            "createAndWrap",
            ["prior", "initial"],
            ["Counter", "Int"],
        ),
    ] {
        let skeleton = emit_class_state_signature_source(source, "PairFactory", "Factory.scala")
            .expect("the real mixed signature should validate and project without its body");
        assert_eq!(skeleton.omitted_bodies().len(), 1);
        let file = TastyFile::parse_and_validate_scala_3_9(skeleton.provisional_bytes()).unwrap();
        let index = file.ast_address_index().unwrap();
        let method = skeleton
            .declarations()
            .iter()
            .find_map(|declaration| {
                let node = index.get(declaration.address)?;
                let body = node.decode_defdef_body().ok()?;
                (file.render_name(body.name).ok()?.as_str() == method_name).then_some(body)
            })
            .expect("method declaration is present");
        assert_eq!(
            method.rhs, None,
            "signature projection must omit body syntax"
        );
        assert_eq!(method.parameters().count(), 2);
        assert_eq!(
            method
                .parameters()
                .map(|parameter| file.render_name(parameter.name()).unwrap())
                .collect::<Vec<_>>(),
            parameter_names
        );
        assert_eq!(
            method
                .parameters()
                .map(|parameter| {
                    let body = parameter.decode_body().unwrap();
                    assert_eq!(raw_tree_tag(&body.type_tree), IDENTTPT_TAG);
                    let StructuredTree::Ident(ident) = body.type_tree.decode_structured().unwrap()
                    else {
                        panic!("parameter type uses source identifier syntax")
                    };
                    file.render_name(ident.name).unwrap()
                })
                .collect::<Vec<_>>(),
            parameter_types
        );
        assert_eq!(raw_tree_tag(&method.return_type), IDENTTPT_TAG);
        let StructuredTree::Ident(result_type) = method.return_type.decode_structured().unwrap()
        else {
            panic!("method result uses source identifier syntax")
        };
        assert_eq!(file.render_name(result_type.name).unwrap(), "Pair");
        let method_symbol = skeleton
            .declarations()
            .iter()
            .find(|declaration| {
                index
                    .get(declaration.address)
                    .and_then(|node| node.decode_defdef_body().ok())
                    .is_some_and(|body| {
                        file.render_name(body.name).ok().as_deref() == Some(method_name)
                    })
            })
            .unwrap()
            .symbol;
        let parameter_symbols = skeleton
            .declarations()
            .iter()
            .filter(|declaration| declaration.owner == method_symbol)
            .map(|declaration| declaration.symbol)
            .collect::<Vec<_>>();
        assert_eq!(parameter_symbols.len(), 2);
        assert_ne!(parameter_symbols[0], parameter_symbols[1]);
    }

    let unsupported = [
        "package example\nclass Counter(start: Int)\nclass Pair(first: Counter, second: Counter)\nclass PairFactory:\n  def reverse(seed: Int, existing: Counter): Pair = new Pair(existing, new Counter(seed))\n",
        "package example\nclass Counter(start: Int)\nclass Pair(first: Counter, second: Counter)\nclass PairFactory:\n  def extra(existing: Counter, seed: Int, tail: Boolean): Pair = new Pair(existing, new Counter(seed))\n",
    ];
    for source in unsupported {
        assert!(
            matches!(
                emit_class_state_signature_source(source, "PairFactory", "Factory.scala"),
                Err(PickleError::MalformedType {
                    role: TypeRole::Parameter,
                    ..
                })
            ),
            "mixed formals in unsupported declaration order/arity must reject"
        );
    }
    assert!(matches!(
        emit_class_state_source(first, "PairFactory", "Factory.scala", None),
        Err(PickleError::Unsupported {
            feature: UnsupportedFeature::BodyExpression,
            ..
        })
    ));
}

#[test]
fn class_state_lowers_implicit_and_explicit_private_primitive_field_reads() {
    let source = "package example\nclass PrivateFields:\n  private val seed: Int = 42\n  private val enabled: Boolean = true\n  private var counter: Int = 0\n  def seedValue(): Int = seed\n  def seedViaThis(): Int = this.seed\n  def enabledValue(): Boolean = enabled\n";
    let source = source.replace(
        "  def enabledValue(): Boolean = enabled\n",
        "  def enabledValue(): Boolean = enabled\n  def shadowedSeed(): Int = { val seed: Int = 7; seed }\n  def constant(): Int = 1\n  def enabledBranch(): Int = if enabled then 1 else 0\n  def enabledViaThis(): Boolean = this.enabled\n  def disabled(): Boolean = !enabled\n  def seedBranch(flag: Boolean): Int = if flag then seed else 0\n  def seedViaThisBranch(flag: Boolean): Int = if flag then this.seed else 0\n  def seedParenBranch(flag: Boolean): Int = if flag then (seed) else 0\n  def seedBlockBranch(flag: Boolean): Int = if flag then { seed } else 0\n  def seedBlockAfterLocal(flag: Boolean): Int = if flag then { val saved: Int = 1; this.seed } else 0\n",
    );
    let output = emit_class_state_source(&source, "PrivateFields", "PrivateFields.scala", None)
        .expect("canonical private field reads and local shadowing should serialize");
    let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
    let index = file.ast_address_index().unwrap();
    let methods = &output.declarations()[5..8];
    let bodies = methods
        .iter()
        .map(|declaration| {
            index
                .get(declaration.address)
                .unwrap()
                .decode_defdef_body()
                .unwrap()
        })
        .collect::<Vec<_>>();
    assert_eq!(bodies.len(), 3);
    assert!(bodies.iter().all(|body| {
        let rhs = body.rhs.as_ref().unwrap();
        raw_tree_tag(rhs) == SELECT_TAG
    }));
    assert_eq!(file.render_name(bodies[0].name).unwrap(), "seedValue");
    assert_eq!(file.render_name(bodies[1].name).unwrap(), "seedViaThis");
    assert_eq!(file.render_name(bodies[2].name).unwrap(), "enabledValue");
    assert!(output.body(output.declarations()[8].symbol).is_some());

    if std::env::var_os("RUN_SCALA_ORACLE").is_some() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let candidate = root.join("target/issue-1392/generated/example/PrivateFields.tasty");
        std::fs::create_dir_all(candidate.parent().unwrap()).unwrap();
        std::fs::write(&candidate, output.bytes()).unwrap();
        let result = Command::new("python3")
            .arg(root.join("tools/tasty-pickler-oracle/run.py"))
            .arg("verify")
            .arg(&candidate)
            .arg("--runtime")
            .env("TMPDIR", root.join("target/issue-1392/tmp"))
            .status()
            .expect("start the pinned Scala 3.9 -from-tasty gate");
        assert!(result.success(), "PrivateFields -from-tasty gate failed");
    }
}

#[test]
fn class_state_serializes_private_mutable_field_assignments() {
    let source = "package example\nclass MutableFieldWrites:\n  private var current: Int = 0\n  private var enabled: Boolean = false\n  def get(): Int = current\n  def set(value: Int): Unit = (current = value)\n  def isEnabled(): Boolean = enabled\n  def setEnabled(value: Boolean): Unit = enabled = value\n  def increment(): Int =\n    current = current + 1\n    current\n";
    let output = emit_class_state_source(
        source,
        "MutableFieldWrites",
        "MutableFieldWrites.scala",
        None,
    )
    .expect("private mutable field assignment should preserve source TASTy semantics");
    assert_eq!(
        output.intended_tasty_path(),
        "example/MutableFieldWrites.tasty"
    );
    TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();

    let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
    let addresses = file.ast_address_index().unwrap();
    let methods = output.declarations()[3..]
        .iter()
        .filter_map(|declaration| {
            let body = addresses
                .get(declaration.address)
                .unwrap()
                .decode_defdef_body()
                .ok()?;
            Some((file.render_name(body.name).unwrap(), body.rhs?))
        })
        .collect::<HashMap<_, _>>();
    let RawTree::LengthNode(set_node) = &methods["set"] else {
        panic!("set body must be ASSIGN")
    };
    assert_eq!(set_node.tag, ASSIGN_TAG);
    let set = set_node.decode_assign().unwrap();
    let RawTree::NatAst { tag, child, .. } = set.left else {
        panic!("field assignment target must be SELECT")
    };
    assert_eq!(tag, SELECT_TAG);
    let RawTree::Ast { tag, .. } = *child else {
        panic!("field assignment receiver must be QUALTHIS")
    };
    assert_eq!(tag, QUALTHIS_TAG);
    assert_eq!(raw_tree_tag(&set.right), TERMREFDIRECT_TAG);

    let RawTree::LengthNode(increment_node) = &methods["increment"] else {
        panic!("increment body must preserve its source block")
    };
    assert_eq!(increment_node.tag, BLOCK_TAG);
    let StructuredNode::Block(increment) = increment_node.decode_structured().unwrap() else {
        panic!("increment body must decode as BLOCK")
    };
    assert_eq!(increment.stats.len(), 1);
    let RawTree::LengthNode(assign_node) = &increment.stats[0] else {
        panic!("increment statement must be ASSIGN")
    };
    assert_eq!(assign_node.tag, ASSIGN_TAG);
    let assignment = assign_node.decode_assign().unwrap();
    assert_eq!(raw_tree_tag(&assignment.left), SELECT_TAG);
    assert_eq!(raw_tree_tag(&increment.expression), SELECT_TAG);

    if std::env::var_os("RUN_SCALA_ORACLE").is_some() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let candidate = root.join("target/issue-1393/generated/example/MutableFieldWrites.tasty");
        std::fs::create_dir_all(candidate.parent().unwrap()).unwrap();
        std::fs::write(&candidate, output.bytes()).unwrap();
        let result = Command::new("python3")
            .arg(root.join("tools/tasty-pickler-oracle/run.py"))
            .arg("verify")
            .arg(&candidate)
            .arg("--runtime")
            .env("TMPDIR", root.join("target/issue-1393/tmp"))
            .status()
            .expect("start the pinned Scala 3.9 mutable field gate");
        assert!(
            result.success(),
            "MutableFieldWrites -from-tasty gate failed"
        );
    }
}

#[test]
fn class_state_rejects_inconsistent_mutability_metadata() {
    let source = "package example\nclass ImmutableTarget:\n  private var current: Int = 0\n  def set(value: Int): Unit = current = value\n";
    with_mutable_frontend(
        source,
        "ImmutableTarget",
        "ImmutableTarget.scala",
        |store,
         ast,
         source,
         index,
         definitions,
         typed_ast,
         class,
         members,
         constructor,
         bindings| {
            let field = members
                .iter()
                .find_map(|member| match member {
                    ClassMemberPicklePlan::Field(field) => Some(field.symbol),
                    _ => None,
                })
                .unwrap();
            store.symbols.get_mut(field).flags = SymbolFlags::EMPTY;
            let class_tree = class_tree_for(ast, source, index, class);
            let rejected = ClassStatePicklePlan {
                store,
                definitions,
                source_ast: ast,
                typed_ast,
                source_index: index,
                typed_bindings: &bindings,
                source: SourceMetadata {
                    id: source,
                    name: "ImmutableTarget.scala".into(),
                },
                class,
                class_tree,
                constructor,
                members: &members,
            }
            .validate()
            .is_err();
            assert!(rejected, "immutable assignment target accepted");
        },
    );
}

#[test]
fn class_state_rejects_assignment_retargeted_to_readonly_field() {
    for (ty, value) in [
        ("Int", "1"),
        ("Boolean", "true"),
        ("Long", "1L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        let source = format!(
            "package example\nclass ReadonlyAssignmentTarget:\n  private val immutable: {ty} = {value}\n  private var current: {ty} = {value}\n  def immutableValue(): {ty} = immutable\n  def set(value: {ty}): Unit = current = value\n"
        );
        let result = emit_class_state_source(
            &source,
            "ReadonlyAssignmentTarget",
            "ReadonlyAssignmentTarget.scala",
            Some(TestCorruption::ImmutableFieldAssignmentTarget {
                method: "set",
                field_reader: "immutableValue",
            }),
        );
        assert!(matches!(
            result,
            Err(PickleError::Reference {
                reason: ReferenceError::Metadata,
                ..
            })
        ));
    }
}

#[test]
fn class_state_rejects_cyclic_unit_parentheses_with_depth_error() {
    let source = "package example\nclass CyclicUnitParentheses:\n  private var current: Int = 0\n  def set(value: Int): Unit = (current = value)\n";
    assert!(matches!(
        emit_class_state_source(
            source,
            "CyclicUnitParentheses",
            "CyclicUnitParentheses.scala",
            Some(TestCorruption::ParenthesizedUnitCycle { method: "set" }),
        ),
        Err(PickleError::LimitExceeded {
            kind: LimitKind::ExpressionDepth,
            ..
        })
    ));
}

#[test]
fn class_state_registers_local_values_and_rejects_forged_method_bodies() {
    let source = "package example\nclass LocalState:\n  private val seed: Int = 1\n  def run(): Int = { val saved: Int = 1; saved + 1 }\n  def sumTo(limit: Int): Int = { var total: Int = 0; var index: Int = 0; while index < limit do { total = total + index; index = index + 1 }; total }\n";
    let output = emit_class_state_source(source, "LocalState", "LocalState.scala", None).unwrap();
    assert_eq!(output.declarations().len(), 9);

    let corrupt = "package example\nclass CorruptBody:\n  private val seed: Int = 1\n  def constant(): Int = 1\n";
    assert!(
        emit_class_state_source(
            corrupt,
            "CorruptBody",
            "CorruptBody.scala",
            Some(TestCorruption::LiteralMethod("constant")),
        )
        .is_err()
    );
}

#[test]
fn class_state_rejects_shadowed_names_retargeted_to_fields() {
    let source = "package example\nclass ShadowedFields:\n  private val seed: Int = 42\n  def seedValue(): Int = seed\n  def take(seed: Int): Int = seed\n  def local(): Int = { val seed: Int = 7; seed }\n";
    for method in ["take", "local"] {
        let result = emit_class_state_source(
            source,
            "ShadowedFields",
            "ShadowedFields.scala",
            Some(TestCorruption::ShadowedFieldTarget {
                method,
                field_reader: "seedValue",
                identifier: "seed",
            }),
        );
        assert!(result.is_err(), "forged field target accepted in {method}");
    }
}

#[test]
fn class_state_artifact_path_keeps_nested_package_owner_components() {
    let source = "package example.nested\nclass NestedFields:\n  private val seed: Int = 1\n  def constant: Int = 1\n";
    let output =
        emit_class_state_source(source, "NestedFields", "NestedFields.scala", None).unwrap();
    assert_eq!(
        output.intended_tasty_path(),
        "example/nested/NestedFields.tasty"
    );
}

#[test]
fn unsupported_visibility_order_and_missing_bindings_are_rejected() {
    let source = "package example\nclass PrivateValues:\n  private val seed: Int = 42\n  private val enabled: Boolean = true\n";
    with_frontend(source, |ast, source, index, definitions, typer| {
        let (class, mut members, constructor, bindings) = class_state_plan(
            ast,
            source,
            index,
            definitions,
            typer,
            "PrivateValues",
            "PrivateValues.scala",
        );
        let class_tree = ast
            .iter()
            .find_map(|(tree, node)| {
                (index.symbol_at(source, tree) == Some(class)
                    && matches!(node.kind, TreeKind::TypeDef(_)))
                .then_some(tree)
            })
            .unwrap();
        macro_rules! make_plan {
            ($members:expr, $bindings:expr) => {
                ClassStatePicklePlan {
                    store: typer.store(),
                    definitions,
                    source_ast: ast,
                    typed_ast: typer.typed_ast(),
                    source_index: index,
                    typed_bindings: $bindings,
                    source: SourceMetadata {
                        id: source,
                        name: "PrivateValues.scala".into(),
                    },
                    class,
                    class_tree,
                    constructor: constructor.clone(),
                    members: $members,
                }
            };
        }
        members.swap(0, 1);
        assert!(matches!(
            make_plan!(&members, &bindings).validate(),
            Err(PickleError::SourceOrder { .. })
        ));
        members.swap(0, 1);
        let missing = Bindings::default();
        assert!(matches!(
            make_plan!(&members, &missing).validate(),
            Err(PickleError::FieldInitializerBinding { .. })
        ));

        let mut wrong_type = members.clone();
        let ClassMemberPicklePlan::Field(field) = &mut wrong_type[0] else {
            unreachable!()
        };
        field.declared_type = definitions.boolean;
        assert!(matches!(
            make_plan!(&wrong_type, &bindings).validate(),
            Err(PickleError::FieldType { .. })
        ));

        let mut stale_bindings = bindings.0.clone();
        let ClassMemberPicklePlan::Field(field) = members[0] else {
            unreachable!()
        };
        let TreeKind::ValDef(definition) = &ast.get(field.source_tree).kind else {
            unreachable!()
        };
        let source_rhs = definition.rhs.unwrap();
        let mut foreign_arena = AstArena::<Typed>::new();
        let stale_tree = foreign_arena.alloc(Tree {
            kind: TreeKind::Literal(Literal {
                value: Constant::Int(0),
            }),
            position: ast.get(source_rhs).position,
            ty: definitions.int,
        });
        stale_bindings.insert((source, source_rhs), stale_tree);
        let stale_bindings = Bindings(stale_bindings, HashMap::new(), Vec::new());
        let mut stale_members = members.clone();
        let ClassMemberPicklePlan::Field(field) = &mut stale_members[0] else {
            unreachable!()
        };
        field.typed_initializer = stale_tree;
        let empty_typed_arena = AstArena::<Typed>::new();
        let invalid_plan = ClassStatePicklePlan {
            store: typer.store(),
            definitions,
            source_ast: ast,
            typed_ast: &empty_typed_arena,
            source_index: index,
            typed_bindings: &stale_bindings,
            source: SourceMetadata {
                id: source,
                name: "PrivateValues.scala".into(),
            },
            class,
            class_tree,
            constructor: constructor.clone(),
            members: &stale_members,
        };
        assert!(matches!(
            invalid_plan.validate(),
            Err(PickleError::InvalidTypedTree { tree }) if tree == stale_tree
        ));
    });

    let private_this = "package example\nclass PrivateThis:\n  private[this] val seed: Int = 42\n";
    with_frontend(private_this, |ast, source, index, definitions, typer| {
        let (class, members, constructor, bindings) = class_state_plan(
            ast,
            source,
            index,
            definitions,
            typer,
            "PrivateThis",
            "PrivateThis.scala",
        );
        let class_tree = ast
            .iter()
            .find_map(|(tree, node)| {
                (index.symbol_at(source, tree) == Some(class)
                    && matches!(node.kind, TreeKind::TypeDef(_)))
                .then_some(tree)
            })
            .unwrap();
        assert!(matches!(
            ClassStatePicklePlan {
                store: typer.store(),
                definitions,
                source_ast: ast,
                typed_ast: typer.typed_ast(),
                source_index: index,
                typed_bindings: &bindings,
                source: SourceMetadata {
                    id: source,
                    name: "PrivateThis.scala".into()
                },
                class,
                class_tree,
                constructor,
                members: &members,
            }
            .validate(),
            Err(PickleError::Unsupported {
                feature: UnsupportedFeature::ClassField,
                ..
            })
        ));
    });

    let unsafe_reads = "package example\nclass UnsafeReads:\n  private val first: Int = second\n  private val second: Int = 1\n";
    with_frontend(unsafe_reads, |ast, source, index, definitions, typer| {
        let (class, members, constructor, bindings) = class_state_plan(
            ast,
            source,
            index,
            definitions,
            typer,
            "UnsafeReads",
            "UnsafeReads.scala",
        );
        let class_tree = ast
            .iter()
            .find_map(|(tree, node)| {
                (index.symbol_at(source, tree) == Some(class)
                    && matches!(node.kind, TreeKind::TypeDef(_)))
                .then_some(tree)
            })
            .unwrap();
        assert!(matches!(
            ClassStatePicklePlan {
                store: typer.store(),
                definitions,
                source_ast: ast,
                typed_ast: typer.typed_ast(),
                source_index: index,
                typed_bindings: &bindings,
                source: SourceMetadata {
                    id: source,
                    name: "UnsafeReads.scala".into()
                },
                class,
                class_tree,
                constructor,
                members: &members,
            }
            .validate(),
            Err(PickleError::Unsupported {
                feature: UnsupportedFeature::UnsafeFieldInitializer,
                ..
            })
        ));
    });
}

#[test]
fn corrupted_initializer_types_and_constructor_records_are_rejected() {
    let source_text = "package example\nclass Counter(start: Int):\n  private val seed: Int = 42\n";
    with_mutable_frontend(
        source_text,
        "Counter",
        "Counter.scala",
        |store,
         ast,
         source,
         index,
         definitions,
         typed_ast,
         class,
         members,
         constructor,
         bindings| {
            let class_tree = class_tree_for(ast, source, index, class);
            let ClassMemberPicklePlan::Field(field) = members[0] else {
                unreachable!()
            };
            let TreeKind::ValDef(definition) = &ast.get(field.source_tree).kind else {
                unreachable!()
            };
            let source_rhs = definition.rhs.unwrap();
            let typed_position = typed_ast.get(field.typed_initializer).position;
            let changed_type = store.types.alloc(Type::Constant(Constant::Int(7)));
            let mut changed_typed_ast = AstArena::<Typed>::new();
            let changed_initializer = changed_typed_ast.alloc(Tree {
                kind: TreeKind::Literal(Literal {
                    value: Constant::Int(7),
                }),
                position: typed_position,
                ty: changed_type,
            });
            let mut changed_members = members.clone();
            let ClassMemberPicklePlan::Field(field) = &mut changed_members[0] else {
                unreachable!()
            };
            field.typed_initializer = changed_initializer;
            let mut changed_bindings = bindings.clone();
            changed_bindings
                .0
                .insert((source, source_rhs), changed_initializer);
            assert!(matches!(
                ClassStatePicklePlan {
                    store,
                    definitions,
                    source_ast: ast,
                    typed_ast: &changed_typed_ast,
                    source_index: index,
                    typed_bindings: &changed_bindings,
                    source: SourceMetadata {
                        id: source,
                        name: "Counter.scala".into(),
                    },
                    class,
                    class_tree,
                    constructor: constructor.clone(),
                    members: &changed_members,
                }
                .validate(),
                Err(PickleError::Unsupported {
                    feature: UnsupportedFeature::UnsafeFieldInitializer,
                    ..
                })
            ));

            let int_symbol = store.types.get(definitions.int).reference_symbol().unwrap();
            let term_ref = store.types.alloc(Type::TermRef {
                prefix: definitions.no_prefix,
                target: TermRefTarget::Symbol(int_symbol),
            });
            let mut malformed_members = members.clone();
            let ClassMemberPicklePlan::Field(field) = &mut malformed_members[0] else {
                unreachable!()
            };
            field.declared_type = term_ref;
            assert!(matches!(
                ClassStatePicklePlan {
                    store,
                    definitions,
                    source_ast: ast,
                    typed_ast,
                    source_index: index,
                    typed_bindings: &bindings,
                    source: SourceMetadata {
                        id: source,
                        name: "Counter.scala".into(),
                    },
                    class,
                    class_tree,
                    constructor: constructor.clone(),
                    members: &malformed_members,
                }
                .validate(),
                Err(PickleError::UnsupportedTypeReference { ty }) if ty == term_ref
            ));

            let invalid_prefix = store.types.alloc(Type::TypeRef {
                prefix: definitions.object_type,
                target: TypeRefTarget::Symbol(int_symbol),
            });
            let mut malformed_members = members.clone();
            let ClassMemberPicklePlan::Field(field) = &mut malformed_members[0] else {
                unreachable!()
            };
            field.declared_type = invalid_prefix;
            assert!(matches!(
                ClassStatePicklePlan {
                    store,
                    definitions,
                    source_ast: ast,
                    typed_ast,
                    source_index: index,
                    typed_bindings: &bindings,
                    source: SourceMetadata {
                        id: source,
                        name: "Counter.scala".into(),
                    },
                    class,
                    class_tree,
                    constructor: constructor.clone(),
                    members: &malformed_members,
                }
                .validate(),
                Err(PickleError::UnsupportedTypeReference { ty }) if ty == invalid_prefix
            ));

            store.symbols.get_mut(constructor.symbol).flags = SymbolFlags::MUTABLE;
            assert!(matches!(
                ClassStatePicklePlan {
                    store,
                    definitions,
                    source_ast: ast,
                    typed_ast,
                    source_index: index,
                    typed_bindings: &bindings,
                    source: SourceMetadata {
                        id: source,
                        name: "Counter.scala".into(),
                    },
                    class,
                    class_tree,
                    constructor: constructor.clone(),
                    members: &members,
                }
                .validate(),
                Err(PickleError::Unsupported {
                    feature: UnsupportedFeature::PrimaryConstructorInput,
                    symbol: Some(symbol),
                }) if symbol == constructor.symbol
            ));
            store.symbols.get_mut(constructor.symbol).flags = SymbolFlags::EMPTY;

            let parameter = constructor.parameter_clauses[0][0];
            let ClassMemberPicklePlan::Field(field) = members[0] else {
                unreachable!()
            };
            let seed = match &ast.get(field.source_tree).kind {
                TreeKind::ValDef(definition) => *definition.name.as_name(),
                _ => unreachable!(),
            };
            store.symbols.get_mut(parameter).name = seed;
            assert!(matches!(
                ClassStatePicklePlan {
                    store,
                    definitions,
                    source_ast: ast,
                    typed_ast,
                    source_index: index,
                    typed_bindings: &bindings,
                    source: SourceMetadata {
                        id: source,
                        name: "Counter.scala".into(),
                    },
                    class,
                    class_tree,
                    constructor,
                    members: &members,
                }
                .validate(),
                Err(PickleError::SourceDefinition { symbol }) if symbol == parameter
            ));
        },
    );
}

#[test]
fn constant_int_type_must_match_typed_literal_value() {
    let source_text = "package example\nclass PrivateValues:\n  private val seed: Int = 42\n";
    with_mutable_frontend(
        source_text,
        "PrivateValues",
        "PrivateValues.scala",
        |store,
         ast,
         source,
         index,
         definitions,
         typed_ast,
         class,
         members,
         constructor,
         bindings| {
            let class_tree = class_tree_for(ast, source, index, class);
            let ClassMemberPicklePlan::Field(field) = members[0] else {
                unreachable!()
            };
            let TreeKind::ValDef(definition) = &ast.get(field.source_tree).kind else {
                unreachable!()
            };
            let source_rhs = definition.rhs.unwrap();
            let typed_position = typed_ast.get(field.typed_initializer).position;
            let changed_type = store.types.alloc(Type::Constant(Constant::Int(7)));
            let mut changed_typed_ast = AstArena::<Typed>::new();
            let changed_initializer = changed_typed_ast.alloc(Tree {
                kind: TreeKind::Literal(Literal {
                    value: Constant::Int(42),
                }),
                position: typed_position,
                ty: changed_type,
            });
            let mut changed_members = members.clone();
            let ClassMemberPicklePlan::Field(field) = &mut changed_members[0] else {
                unreachable!()
            };
            field.typed_initializer = changed_initializer;
            let mut changed_bindings = bindings.clone();
            changed_bindings
                .0
                .insert((source, source_rhs), changed_initializer);

            assert!(matches!(
                ClassStatePicklePlan {
                    store,
                    definitions,
                    source_ast: ast,
                    typed_ast: &changed_typed_ast,
                    source_index: index,
                    typed_bindings: &changed_bindings,
                    source: SourceMetadata {
                        id: source,
                        name: "PrivateValues.scala".into(),
                    },
                    class,
                    class_tree,
                    constructor,
                    members: &changed_members,
                }
                .validate(),
                Err(PickleError::FieldType { actual, .. }) if actual == changed_type
            ));
        },
    );
}

#[test]
fn constant_initializer_types_must_match_boolean_literal_values() {
    let source_text =
        "package example\nclass PrivateValues:\n  private val enabled: Boolean = true\n";
    with_mutable_frontend(
        source_text,
        "PrivateValues",
        "PrivateValues.scala",
        |store,
         ast,
         source,
         index,
         definitions,
         typed_ast,
         class,
         members,
         constructor,
         bindings| {
            let class_tree = class_tree_for(ast, source, index, class);
            let ClassMemberPicklePlan::Field(field) = members[0] else {
                unreachable!()
            };
            let TreeKind::ValDef(definition) = &ast.get(field.source_tree).kind else {
                unreachable!()
            };
            let source_rhs = definition.rhs.unwrap();
            let typed_position = typed_ast.get(field.typed_initializer).position;
            let changed_type = store.types.alloc(Type::Constant(Constant::Boolean(false)));
            let mut changed_typed_ast = AstArena::<Typed>::new();
            let changed_initializer = changed_typed_ast.alloc(Tree {
                kind: TreeKind::Literal(Literal {
                    value: Constant::Boolean(true),
                }),
                position: typed_position,
                ty: changed_type,
            });
            let mut changed_members = members.clone();
            let ClassMemberPicklePlan::Field(field) = &mut changed_members[0] else {
                unreachable!()
            };
            field.typed_initializer = changed_initializer;
            let mut changed_bindings = bindings.clone();
            changed_bindings
                .0
                .insert((source, source_rhs), changed_initializer);

            assert!(matches!(
                ClassStatePicklePlan {
                    store,
                    definitions,
                    source_ast: ast,
                    typed_ast: &changed_typed_ast,
                    source_index: index,
                    typed_bindings: &changed_bindings,
                    source: SourceMetadata {
                        id: source,
                        name: "PrivateValues.scala".into(),
                    },
                    class,
                    class_tree,
                    constructor,
                    members: &changed_members,
                }
                .validate(),
                Err(PickleError::FieldType { actual, .. }) if actual == changed_type
            ));
        },
    );
}

#[test]
fn constant_types_are_limited_to_initializer_expressions() {
    let source_text = "package example\nclass Counter(start: Int):\n  private val seed: Int = 42\n";
    with_mutable_frontend(
        source_text,
        "Counter",
        "Counter.scala",
        |store,
         ast,
         source,
         index,
         definitions,
         typed_ast,
         class,
         members,
         constructor,
         bindings| {
            let class_tree = class_tree_for(ast, source, index, class);
            let ClassMemberPicklePlan::Field(field) = members[0] else {
                unreachable!()
            };
            let constant = store.types.alloc(Type::Constant(Constant::Int(7)));

            let original_field_info = store.symbols.get(field.symbol).info;
            store.symbols.get_mut(field.symbol).info = SymbolInfo::Complete(constant);
            assert!(matches!(
                ClassStatePicklePlan {
                    store,
                    definitions,
                    source_ast: ast,
                    typed_ast,
                    source_index: index,
                    typed_bindings: &bindings,
                    source: SourceMetadata {
                        id: source,
                        name: "Counter.scala".into(),
                    },
                    class,
                    class_tree,
                    constructor: constructor.clone(),
                    members: &members,
                }
                .validate(),
                Err(PickleError::FieldType { symbol, .. }) if symbol == field.symbol
            ));
            store.symbols.get_mut(field.symbol).info = original_field_info;

            let original_constructor_info = store.symbols.get(constructor.symbol).info;
            let SymbolInfo::Complete(signature_id) = original_constructor_info else {
                panic!("constructor signature is complete")
            };
            let Some(Type::Method(mut signature)) = store.types.try_get(signature_id).cloned()
            else {
                panic!("constructor has a method signature")
            };
            signature.params[0].ty = constant;
            let malformed_signature = store.types.alloc(Type::Method(signature));
            store.symbols.get_mut(constructor.symbol).info =
                SymbolInfo::Complete(malformed_signature);
            assert!(matches!(
                ClassStatePicklePlan {
                    store,
                    definitions,
                    source_ast: ast,
                    typed_ast,
                    source_index: index,
                    typed_bindings: &bindings,
                    source: SourceMetadata {
                        id: source,
                        name: "Counter.scala".into(),
                    },
                    class,
                    class_tree,
                    constructor: constructor.clone(),
                    members: &members,
                }
                .validate(),
                Err(PickleError::UnsupportedTypeReference { .. })
            ));
            store.symbols.get_mut(constructor.symbol).info = original_constructor_info;

            let parameter = constructor.parameter_clauses[0][0];
            let original_parameter_info = store.symbols.get(parameter).info;
            store.symbols.get_mut(parameter).info = SymbolInfo::Complete(constant);
            assert!(matches!(
                ClassStatePicklePlan {
                    store,
                    definitions,
                    source_ast: ast,
                    typed_ast,
                    source_index: index,
                    typed_bindings: &bindings,
                    source: SourceMetadata {
                        id: source,
                        name: "Counter.scala".into(),
                    },
                    class,
                    class_tree,
                    constructor,
                    members: &members,
                }
                .validate(),
                Err(PickleError::UnsupportedTypeReference { .. })
            ));
            store.symbols.get_mut(parameter).info = original_parameter_info;
        },
    );
}

#[test]
fn constructor_parameter_initializer_references_match_source_name_target_and_prefix() {
    let source_text = "package example\nclass Counter(start: Int, other: Int):\n  private val seed: Int = start\n";
    with_mutable_frontend(
        source_text,
        "Counter",
        "Counter.scala",
        |store,
         ast,
         source,
         index,
         definitions,
         typed_ast,
         class,
         members,
         constructor,
         bindings| {
            let class_tree = class_tree_for(ast, source, index, class);
            let ClassMemberPicklePlan::Field(field) = members[0] else {
                unreachable!()
            };
            let TreeKind::ValDef(definition) = &ast.get(field.source_tree).kind else {
                unreachable!()
            };
            let source_rhs = definition.rhs.unwrap();
            let parameter = constructor.parameter_clauses[0][0];
            let other = constructor.parameter_clauses[0][1];
            let TreeKind::DefDef(constructor_definition) = &ast.get(constructor.source_tree).kind
            else {
                unreachable!()
            };
            let class_parameter = index
                .symbol_at(source, constructor_definition.value_param_clauses[0][0])
                .expect("class-owned canonical parameter identity");
            let mut changed_bindings = bindings.clone();

            for (prefix, target) in [
                (definitions.no_prefix, other),
                (definitions.object_type, parameter),
                (definitions.no_prefix, class_parameter),
            ] {
                let bad_type = store.types.alloc(Type::TermRef {
                    prefix,
                    target: TermRefTarget::Symbol(target),
                });
                let mut changed_typed_ast = clone_typed_ast(typed_ast);
                let mut changed_initializer =
                    changed_typed_ast.get(field.typed_initializer).clone();
                changed_initializer.ty = bad_type;
                let changed_initializer = changed_typed_ast.alloc(changed_initializer);
                let mut changed_members = members.clone();
                let ClassMemberPicklePlan::Field(field) = &mut changed_members[0] else {
                    unreachable!()
                };
                field.typed_initializer = changed_initializer;
                changed_bindings
                    .0
                    .insert((source, source_rhs), changed_initializer);
                assert!(matches!(
                    ClassStatePicklePlan {
                        store,
                        definitions,
                        source_ast: ast,
                        typed_ast: &changed_typed_ast,
                        source_index: index,
                        typed_bindings: &changed_bindings,
                        source: SourceMetadata {
                            id: source,
                            name: "Counter.scala".into(),
                        },
                        class,
                        class_tree,
                        constructor: constructor.clone(),
                        members: &changed_members,
                    }
                    .validate(),
                    Err(PickleError::Unsupported {
                        feature: UnsupportedFeature::UnsafeFieldInitializer,
                        ..
                    })
                ));
            }
        },
    );
}

#[test]
fn signed_and_full_width_int_literals_keep_exact_source_values() {
    let source_text = "package example\nclass LiteralEdges:\n  private val minusOne: Int = -1\n  private val minInt: Int = -2147483648\n  private val hexOnes: Int = 0xffffffff\n  private val hexMin: Int = 0x80000000\n";
    with_frontend(source_text, |ast, source, index, definitions, typer| {
        let (class, members, constructor, bindings) = class_state_plan(
            ast,
            source,
            index,
            definitions,
            typer,
            "LiteralEdges",
            "LiteralEdges.scala",
        );
        let class_tree = class_tree_for(ast, source, index, class);
        assert_eq!(members.len(), 4);
        ClassStatePicklePlan {
            store: typer.store(),
            definitions,
            source_ast: ast,
            typed_ast: typer.typed_ast(),
            source_index: index,
            typed_bindings: &bindings,
            source: SourceMetadata {
                id: source,
                name: "LiteralEdges.scala".into(),
            },
            class,
            class_tree,
            constructor,
            members: &members,
        }
        .validate()
        .unwrap();
    });
}

#[test]
fn numeric_field_literals_preserve_exact_values_and_mutability() {
    for (ty, literal, tag, expected) in [
        (
            "Long",
            "-9223372036854775808L",
            LONGCONST_TAG,
            TermValue::LongInt(i64::MIN),
        ),
        (
            "Long",
            "9223372036854775807L",
            LONGCONST_TAG,
            TermValue::LongInt(i64::MAX),
        ),
        (
            "Long",
            "0xffffffffffffffffL",
            LONGCONST_TAG,
            TermValue::LongInt(-1),
        ),
        (
            "Long",
            "0x8000000000000000L",
            LONGCONST_TAG,
            TermValue::LongInt(i64::MIN),
        ),
        (
            "Long",
            "9_000_000_000L",
            LONGCONST_TAG,
            TermValue::LongInt(9_000_000_000),
        ),
        ("Float", "0.0f", FLOATCONST_TAG, TermValue::Int(0)),
        ("Float", "-0.0f", FLOATCONST_TAG, TermValue::Int(i32::MIN)),
        ("Float", "1.4e-45f", FLOATCONST_TAG, TermValue::Int(1)),
        (
            "Float",
            "3.4028235e38f",
            FLOATCONST_TAG,
            TermValue::Int(0x7f7fffff),
        ),
        (
            "Float",
            "-1.5F",
            FLOATCONST_TAG,
            TermValue::Int((-1.5f32).to_bits() as i32),
        ),
        ("Double", "0.0d", DOUBLECONST_TAG, TermValue::LongInt(0)),
        (
            "Double",
            "-0.0d",
            DOUBLECONST_TAG,
            TermValue::LongInt(i64::MIN),
        ),
        ("Double", "4.9e-324", DOUBLECONST_TAG, TermValue::LongInt(1)),
        (
            "Double",
            "1.7976931348623157e308",
            DOUBLECONST_TAG,
            TermValue::LongInt(0x7fefffffffffffff),
        ),
        (
            "Double",
            "1.25",
            DOUBLECONST_TAG,
            TermValue::LongInt(1.25f64.to_bits() as i64),
        ),
    ] {
        for kind in ["val", "var"] {
            let source = format!("package example;class C {{private {kind} x: {ty} = {literal}}}");
            let output = emit_class_state_source(&source, "C", "C.scala", None).unwrap();
            let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
            let index = file.ast_address_index().unwrap();
            let DefinitionBody::ValDef {
                type_tree,
                rhs,
                tail,
                ..
            } = index
                .get(output.declarations()[2].address)
                .unwrap()
                .decode_definition_body()
                .unwrap()
            else {
                panic!()
            };
            assert_eq!(raw_tree_tag(&type_tree), IDENTTPT_TAG);
            let RawTree::Leaf(value) = rhs.unwrap() else {
                panic!()
            };
            assert_eq!(
                (value.tag, value.value),
                (tag, expected.clone()),
                "{ty} {literal}"
            );
            assert_eq!(
                tail.iter()
                    .map(|t| match t {
                        DefinitionTail::Modifier(tag) => *tag,
                        _ => panic!(),
                    })
                    .collect::<Vec<_>>(),
                if kind == "var" {
                    vec![PRIVATE_TAG, LOCAL_TAG, MUTABLE_TAG]
                } else {
                    vec![PRIVATE_TAG, LOCAL_TAG]
                }
            );
        }
    }
}

fn with_numeric_field_plan(text: &str, f: impl FnOnce(&ClassStatePicklePlan<'_>)) {
    with_frontend(text, |ast, source, index, definitions, typer| {
        let (class, members, constructor, bindings) =
            class_state_plan(ast, source, index, definitions, typer, "C", "C.scala");
        f(&ClassStatePicklePlan {
            store: typer.store(),
            definitions,
            source_ast: ast,
            typed_ast: typer.typed_ast(),
            source_index: index,
            typed_bindings: &bindings,
            source: SourceMetadata {
                id: source,
                name: "C.scala".into(),
            },
            class,
            class_tree: class_tree_for(ast, source, index, class),
            constructor,
            members: &members,
        });
    });
}

#[test]
fn numeric_field_validation_rejects_corrupt_initializers_and_metadata_read_only() {
    for (ty, value, kind) in [("Long", "9L"), ("Float", "-0.0f"), ("Double", "1.25")]
        .into_iter()
        .flat_map(|(ty, value)| ["val", "var"].map(|kind| (ty, value, kind)))
    {
        let source = format!(
            "package example;class C {{private {kind} x: {ty} = {value};private var other: Double = 2.5}}"
        );
        with_numeric_field_plan(&source, |plan| {
            let before = format!("{:?}{:?}{:?}", plan.store, plan.source_ast, plan.typed_ast);
            let checked = plan.validate().unwrap();
            assert!(std::ptr::eq(checked.plan().store, plan.store));
            let ClassMemberPicklePlan::Field(field) = plan.members[0] else {
                panic!()
            };
            let ClassMemberPicklePlan::Field(other) = plan.members[1] else {
                panic!()
            };
            let TreeKind::ValDef(def) = &plan.source_ast.get(field.source_tree).kind else {
                panic!()
            };
            let rhs = def.rhs.unwrap();
            for mode in 0..7 {
                let mut typed = clone_typed_ast(plan.typed_ast);
                let mut source = clone_untyped_ast(plan.source_ast);
                let mut bindings = Bindings::default();
                for (id, _) in plan.source_ast.iter() {
                    if let Some(t) = plan.typed_bindings.typed_at(plan.source.id, id) {
                        bindings.0.insert((plan.source.id, id), t);
                    }
                }
                let members = plan.members.to_vec();
                match mode {
                    0 => {
                        let TreeKind::Literal(l) = &mut typed.get_mut(field.typed_initializer).kind
                        else {
                            panic!()
                        };
                        l.value = Constant::Boolean(true);
                    }
                    1 => typed.get_mut(field.typed_initializer).ty = plan.definitions.boolean,
                    2 => {
                        typed.get_mut(field.typed_initializer).position =
                            typed.get(other.typed_initializer).position
                    }
                    3 => {
                        bindings.0.remove(&(plan.source.id, rhs));
                    }
                    4 => {
                        source.get_mut(rhs).kind = plan
                            .source_ast
                            .get({
                                let TreeKind::ValDef(d) =
                                    &plan.source_ast.get(other.source_tree).kind
                                else {
                                    panic!()
                                };
                                d.rhs.unwrap()
                            })
                            .kind
                            .clone()
                    }
                    5 => {
                        let TreeKind::ValDef(d) = &mut source.get_mut(field.source_tree).kind
                        else {
                            panic!()
                        };
                        d.metadata.visibility = None;
                    }
                    6 => {
                        let TreeKind::ValDef(d) = &mut source.get_mut(field.source_tree).kind
                        else {
                            panic!()
                        };
                        d.metadata.modifiers = if kind == "val" {
                            vec![dotty_core::ast::Modifier::Var]
                        } else {
                            vec![]
                        };
                    }
                    _ => unreachable!(),
                }
                let candidate = ClassStatePicklePlan {
                    source_ast: &source,
                    typed_ast: &typed,
                    typed_bindings: &bindings,
                    members: &members,
                    source: plan.source.clone(),
                    constructor: plan.constructor.clone(),
                    ..*plan
                };
                let error = candidate.validate().err().unwrap();
                assert!(
                    match mode {
                        0 | 4 => matches!(
                            error,
                            PickleError::Unsupported {
                                feature: UnsupportedFeature::UnsafeFieldInitializer,
                                ..
                            }
                        ),
                        1 => matches!(error, PickleError::FieldType { .. }),
                        2 => matches!(error, PickleError::FieldInitializerSpan { .. }),
                        3 => matches!(error, PickleError::FieldInitializerBinding { .. }),
                        5 | 6 => matches!(
                            error,
                            PickleError::Unsupported {
                                feature: UnsupportedFeature::ClassField,
                                ..
                            }
                        ),
                        _ => false,
                    },
                    "{ty} mode {mode}: {error:?}"
                );
            }
            assert!(matches!(
                plan.validate_with_limits(ValidationLimits {
                    max_items: 0,
                    ..Default::default()
                }),
                Err(PickleError::LimitExceeded {
                    kind: LimitKind::Items,
                    limit: 0
                })
            ));
            assert_eq!(
                before,
                format!("{:?}{:?}{:?}", plan.store, plan.source_ast, plan.typed_ast)
            );
        });
    }
}

#[test]
fn numeric_fields_preserve_unsafe_initializer_boundaries() {
    for (ty, value) in [("Long", "1L"), ("Float", "1f"), ("Double", "1.0")] {
        let constructor =
            format!("package example;class C(x: {ty}) {{private var y: {ty} = {value}}}");
        with_numeric_field_plan(&constructor, |plan| {
            plan.validate().unwrap();
        });
        for (kind, initializer) in ["val", "var"].into_iter().flat_map(|kind| {
            ["x".to_owned(), format!("{{val y: {ty} = {value};y}}")]
                .map(|initializer| (kind, initializer))
        }) {
            let source =
                format!("package example;class C {{private {kind} x: {ty} = {initializer}}}");
            with_numeric_field_plan(&source, |plan| {
                assert!(matches!(
                    plan.validate(),
                    Err(PickleError::Unsupported {
                        feature: UnsupportedFeature::UnsafeFieldInitializer,
                        ..
                    })
                ))
            });
        }
    }
}

#[test]
fn primitive_field_reads_and_assignments_preserve_receiver_and_shadowed_formal_identity() {
    for (ty, value) in [
        ("Int", "0"),
        ("Boolean", "true"),
        ("Long", "0L"),
        ("Float", "0f"),
        ("Double", "0.0"),
    ] {
        let source = format!(
            "package example;class C {{private var value: {ty} = {value};def get(): {ty} = value;def explicit(): {ty} = this.value;def set(value: {ty}): Unit = this.value = value;def assign(x: {ty}): Unit = value = x}}"
        );
        let output = emit_class_state_source(&source, "C", "C.scala", None).unwrap();
        let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
        let index = file.ast_address_index().unwrap();
        let field = output.declarations()[2];
        for (declaration, explicit) in output.declarations()[3..]
            .iter()
            .zip([false, true, true, false])
        {
            let method = index
                .get(declaration.address)
                .unwrap()
                .decode_defdef_body()
                .unwrap();
            let rhs = method.rhs.unwrap();
            let selected = if matches!(
                file.render_name(method.name).unwrap().as_str(),
                "set" | "assign"
            ) {
                let RawTree::LengthNode(assign) = rhs else {
                    panic!()
                };
                let assigned = assign.decode_assign().unwrap();
                let RawTree::Leaf(ref reference) = assigned.right else {
                    panic!()
                };
                assert_eq!(reference.tag, TERMREFDIRECT_TAG);
                // The parameter address must be a method-owned PARAM, not the field VALDEF.
                let TermValue::AstRef(address) = reference.value else {
                    panic!()
                };
                assert_ne!(address, field.address);
                let parameter = output
                    .declarations()
                    .iter()
                    .find(|p| {
                        p.owner == declaration.symbol
                            && index.get(p.address).unwrap().tag == PARAM_TAG
                    })
                    .unwrap();
                assert_eq!(address, parameter.address);
                assigned.left
            } else {
                rhs
            };
            let RawTree::NatAst {
                tag,
                value: field_name,
                child,
                ..
            } = selected
            else {
                panic!()
            };
            assert_eq!(tag, SELECT_TAG);
            assert_eq!(file.render_name(field_name).unwrap(), "value");
            assert!(
                matches!(*child,RawTree::Ast{tag,..} if tag==if explicit {THIS_TAG}else{QUALTHIS_TAG})
            );
        }
    }
}

#[test]
fn numeric_field_reads_reject_locals_and_formals_retargeted_to_the_field() {
    for (ty, value) in [("Long", "1L"), ("Float", "-0.0f"), ("Double", "1.25")] {
        let source = format!(
            "package example;class C {{private var seed: {ty} = {value};def read(): {ty} = seed;def take(seed: {ty}): {ty} = seed;def local(): {ty} = {{val seed: {ty} = {value};seed}}}}"
        );
        for method in ["take", "local"] {
            let error = emit_class_state_source(
                &source,
                "C",
                "C.scala",
                Some(TestCorruption::ShadowedFieldTarget {
                    method,
                    field_reader: "read",
                    identifier: "seed",
                }),
            )
            .unwrap_err();
            assert!(
                match method {
                    "take" => matches!(
                        error,
                        PickleError::Reference {
                            reason: ReferenceError::NotRegistered,
                            ..
                        }
                    ),
                    "local" => matches!(error, PickleError::BodyType { .. }),
                    _ => false,
                },
                "{ty} {method}: {error:?}"
            );
        }
    }
}

#[test]
fn earlier_primitive_field_initializers_validate_and_emit_selects() {
    for (ty, literal) in [
        ("Int", "1"),
        ("Boolean", "true"),
        ("Long", "1L"),
        ("Float", "1f"),
        ("Double", "1.0"),
    ] {
        for rhs in ["first", "this.first"] {
            let source = format!(
                "package example;class C {{private var first: {ty} = {literal};private val second: {ty} = {rhs}}}"
            );
            with_numeric_field_plan(&source, |plan| {
                let before = plan.store.checkpoint();
                let output = plan.validate().unwrap().pickle().unwrap();
                let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
                let index = file.ast_address_index().unwrap();
                let DefinitionBody::ValDef {
                    rhs:
                        Some(RawTree::NatAst {
                            tag, value, child, ..
                        }),
                    ..
                } = index
                    .get(output.declarations()[3].address)
                    .unwrap()
                    .decode_definition_body()
                    .unwrap()
                else {
                    panic!()
                };
                assert_eq!(tag, SELECT_TAG);
                assert_eq!(file.render_name(value).unwrap(), "first");
                assert!(
                    matches!(*child, RawTree::Ast {tag, ..} if tag == if rhs.starts_with("this.") { THIS_TAG } else { QUALTHIS_TAG })
                );
                assert_eq!(before, plan.store.checkpoint());
            });
        }
    }
}

#[test]
fn field_copy_validation_rejects_self_forward_and_computed_reads() {
    for (ty, value) in [
        ("Int", "1"),
        ("Boolean", "true"),
        ("Long", "1L"),
        ("Float", "1f"),
        ("Double", "1.0"),
    ] {
        for rhs in [
            "second".into(),
            "this.second".into(),
            "later".into(),
            "this.later".into(),
            format!("{{val saved: {ty} = first;saved}}"),
        ] {
            let source = format!(
                "package example;class C {{private val first: {ty} = {value};private var second: {ty} = {rhs};private val later: {ty} = {value}}}"
            );
            with_numeric_field_plan(&source, |plan| {
                let ClassMemberPicklePlan::Field(second) = plan.members[1] else {
                    panic!()
                };
                assert!(matches!(plan.validate(), Err(PickleError::Unsupported {
                    feature: UnsupportedFeature::UnsafeFieldInitializer, symbol: Some(symbol)
                }) if symbol == second.symbol));
            });
        }
    }
}

#[test]
fn field_copy_validation_authenticates_reference_and_receiver_edges_read_only() {
    for (ty, value) in [
        ("Int", "1"),
        ("Boolean", "true"),
        ("Long", "1L"),
        ("Float", "1f"),
        ("Double", "1.0"),
    ] {
        for explicit in [false, true] {
            let rhs = if explicit { "this.first" } else { "first" };
            let source = format!(
                "package example;class C {{private val first: {ty} = {value};private var other: {ty} = {value};private var second: {ty} = {rhs};private val later: {ty} = {value}}}"
            );
            with_mutable_frontend(
                &source,
                "C",
                "C.scala",
                |store,
                 ast,
                 source,
                 index,
                 definitions,
                 typed_ast,
                 class,
                 members,
                 constructor,
                 bindings| {
                    let field = |i| match members[i] {
                        ClassMemberPicklePlan::Field(f) => f,
                        _ => panic!(),
                    };
                    let first = field(0);
                    let other = field(1);
                    let second = field(2);
                    let later = field(3);
                    let TreeKind::ValDef(definition) = &ast.get(second.source_tree).kind else {
                        panic!()
                    };
                    let source_rhs = definition.rhs.unwrap();
                    let Type::TermRef { prefix, .. } =
                        *store.types.get(typed_ast.get(second.typed_initializer).ty)
                    else {
                        panic!()
                    };
                    let wrong_this = store.types.alloc(Type::ThisType {
                        class: definitions.object_class,
                    });
                    let forged_types = [
                        (prefix, second.symbol),
                        (prefix, later.symbol),
                        (prefix, other.symbol),
                        (definitions.no_prefix, first.symbol),
                        (wrong_this, first.symbol),
                    ]
                    .map(|(prefix, target)| {
                        store.types.alloc(Type::TermRef {
                            prefix,
                            target: TermRefTarget::Symbol(target),
                        })
                    });
                    for (mode, forged_type) in forged_types
                        .iter()
                        .copied()
                        .map(Some)
                        .chain([None; 10])
                        .enumerate()
                        .filter(|(mode, _)| explicit || *mode < 10 || *mode == 14)
                    {
                        let mut typed = clone_typed_ast(typed_ast);
                        let mut source_ast = clone_untyped_ast(ast);
                        let mut edges = bindings.clone();
                        let mut candidate_members = members.clone();
                        match mode {
                            0..=4 => {
                                typed.get_mut(second.typed_initializer).ty = forged_type.unwrap()
                            }
                            5 => match &mut source_ast.get_mut(source_rhs).kind {
                                TreeKind::Ident(i) => i.name = store.symbols.get(other.symbol).name,
                                TreeKind::Select(s) => {
                                    s.name = store.symbols.get(other.symbol).name
                                }
                                _ => panic!(),
                            },
                            6 => match &mut typed.get_mut(second.typed_initializer).kind {
                                TreeKind::Ident(i) => i.name = store.symbols.get(other.symbol).name,
                                TreeKind::Select(s) => {
                                    s.name = store.symbols.get(other.symbol).name
                                }
                                _ => panic!(),
                            },
                            7 => typed.get_mut(second.typed_initializer).position = None,
                            8 => {
                                edges.0.remove(&(source, source_rhs));
                            }
                            9..=13 if explicit => {
                                let TreeKind::Select(source_select) = &ast.get(source_rhs).kind
                                else {
                                    panic!()
                                };
                                let TreeKind::Select(typed_select) =
                                    &typed_ast.get(second.typed_initializer).kind
                                else {
                                    panic!()
                                };
                                match mode {
                                    9 => {
                                        edges.0.remove(&(source, source_select.qualifier));
                                    }
                                    10 => typed.get_mut(typed_select.qualifier).position = None,
                                    11 => typed.get_mut(typed_select.qualifier).ty = wrong_this,
                                    12 => {
                                        if let TreeKind::This(this) =
                                            &mut source_ast.get_mut(source_select.qualifier).kind
                                        {
                                            this.qual = Some(store.symbols.get(class).name);
                                        }
                                    }
                                    13 => {
                                        if let TreeKind::This(this) =
                                            &mut typed.get_mut(typed_select.qualifier).kind
                                        {
                                            this.qual = Some(store.symbols.get(class).name);
                                        }
                                    }
                                    _ => unreachable!(),
                                }
                            }
                            9..=13 => {
                                edges
                                    .0
                                    .insert((source, source_rhs), first.typed_initializer);
                            }
                            14 => candidate_members.swap(0, 2),
                            _ => unreachable!(),
                        }
                        let before = format!("{store:?}{source_ast:?}{typed:?}");
                        let candidate = ClassStatePicklePlan {
                            store,
                            definitions,
                            source_ast: &source_ast,
                            typed_ast: &typed,
                            source_index: index,
                            typed_bindings: &edges,
                            source: SourceMetadata {
                                id: source,
                                name: "C.scala".into(),
                            },
                            class,
                            class_tree: class_tree_for(ast, source, index, class),
                            constructor: constructor.clone(),
                            members: &candidate_members,
                        };
                        let error = candidate
                            .validate()
                            .err()
                            .expect("forged field read must fail");
                        assert!(
                            match mode {
                                7 | 10 if mode == 7 || explicit =>
                                    matches!(error, PickleError::FieldInitializerSpan { .. }),
                                8 | 9 =>
                                    matches!(error, PickleError::FieldInitializerBinding { .. }),
                                10..=13 if !explicit =>
                                    matches!(error, PickleError::FieldInitializerBinding { .. }),
                                14 => matches!(error, PickleError::SourceOrder { .. }),
                                _ =>
                                    matches!(error, PickleError::Unsupported {feature: UnsupportedFeature::UnsafeFieldInitializer, symbol: Some(s)} if s == second.symbol),
                            },
                            "{ty} explicit={explicit} mode={mode}: {error:?}"
                        );
                        assert_eq!(before, format!("{store:?}{source_ast:?}{typed:?}"));
                    }
                },
            );
        }
    }
}

#[test]
fn unary_primitive_inputs_keep_distinct_binders_and_exact_field_initializer_reference() {
    for ty in ["Int", "Boolean", "Long", "Float", "Double"] {
        for kind in ["val", "var"] {
            let source = format!(
                "package example;class C(seed: {ty}) {{private {kind} value: {ty} = seed}}"
            );
            with_numeric_field_plan(&source, |plan| {
                let before = plan.store.checkpoint();
                let constructor_parameter = plan.constructor.parameter_clauses[0][0];
                let TreeKind::DefDef(constructor) =
                    &plan.source_ast.get(plan.constructor.source_tree).kind
                else {
                    panic!()
                };
                let template_parameter = plan
                    .source_index
                    .symbol_at(plan.source.id, constructor.value_param_clauses[0][0])
                    .unwrap();
                assert_ne!(template_parameter, constructor_parameter);
                let output = plan.validate().unwrap().pickle().unwrap();
                let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
                let index = file.ast_address_index().unwrap();
                let declaration = |symbol| {
                    output
                        .declarations()
                        .iter()
                        .find(|d| d.symbol == symbol)
                        .unwrap()
                };
                let template = declaration(template_parameter);
                let parameter = declaration(constructor_parameter);
                assert_eq!(template.owner, plan.class);
                assert_eq!(parameter.owner, plan.constructor.symbol);
                assert_ne!(template.address, parameter.address);
                for (declaration, expected_tag, expected_flags) in [
                    (template, TYPEREF_TAG, vec![PRIVATE_TAG, LOCAL_TAG]),
                    (parameter, IDENTTPT_TAG, vec![]),
                ] {
                    let body = index
                        .get(declaration.address)
                        .unwrap()
                        .decode_parameter()
                        .unwrap()
                        .decode_body()
                        .unwrap();
                    let RawTree::NatAst { tag, value, .. } = body.type_tree else {
                        panic!()
                    };
                    assert_eq!(tag, expected_tag);
                    assert_eq!(file.render_name(value).unwrap(), ty);
                    assert_eq!(
                        body.tail
                            .iter()
                            .map(|t| match t {
                                DefinitionTail::Modifier(tag) => *tag,
                                _ => panic!(),
                            })
                            .collect::<Vec<_>>(),
                        expected_flags
                    );
                }
                let ClassMemberPicklePlan::Field(field) = plan.members[0] else {
                    panic!()
                };
                let DefinitionBody::ValDef {
                    rhs: Some(RawTree::Leaf(value)),
                    ..
                } = index
                    .get(declaration(field.symbol).address)
                    .unwrap()
                    .decode_definition_body()
                    .unwrap()
                else {
                    panic!()
                };
                assert_eq!(
                    (value.tag, value.value),
                    (TERMREFDIRECT_TAG, TermValue::AstRef(parameter.address))
                );
                assert_eq!(before, plan.store.checkpoint());
            });
        }
    }
}

#[test]
fn unary_primitive_constructor_corruption_is_rejected_read_only() {
    for ty in ["Int", "Boolean", "Long", "Float", "Double"] {
        let source =
            format!("package example;class C(seed: {ty}) {{private val value: {ty} = seed}}");
        with_mutable_frontend(
            &source,
            "C",
            "C.scala",
            |store,
             ast,
             source,
             index,
             definitions,
             typed_ast,
             class,
             members,
             constructor,
             bindings| {
                let parameter = constructor.parameter_clauses[0][0];
                let TreeKind::DefDef(definition) = &ast.get(constructor.source_tree).kind else {
                    panic!()
                };
                let parameter_tree = definition.value_param_clauses[0][0];
                let template_parameter = index.symbol_at(source, parameter_tree).unwrap();
                let original_parameter = store.symbols.get(parameter).clone();
                let original_template = store.symbols.get(template_parameter).clone();
                let original_constructor = store.symbols.get(constructor.symbol).clone();
                let ClassMemberPicklePlan::Field(field) = members[0] else {
                    panic!()
                };
                let TreeKind::ValDef(field_definition) = &ast.get(field.source_tree).kind else {
                    panic!()
                };
                let rhs = field_definition.rhs.unwrap();
                let wrong_type = if ty == "Int" {
                    definitions.boolean
                } else {
                    definitions.int
                };
                for mode in 0..10 {
                    let mut typed = clone_typed_ast(typed_ast);
                    let mut source_ast = clone_untyped_ast(ast);
                    let mut edges = bindings.clone();
                    match mode {
                        0 => {
                            store.symbols.get_mut(parameter).info = SymbolInfo::Complete(wrong_type)
                        }
                        1 => {
                            let SymbolInfo::Complete(signature) = original_constructor.info else {
                                panic!()
                            };
                            let Type::Method(mut signature) = store.types.get(signature).clone()
                            else {
                                panic!()
                            };
                            signature.params[0].ty = wrong_type;
                            store.symbols.get_mut(constructor.symbol).info =
                                SymbolInfo::Complete(store.types.alloc(Type::Method(signature)));
                        }
                        2 => {
                            store.symbols.get_mut(template_parameter).info =
                                SymbolInfo::Complete(wrong_type)
                        }
                        3 | 4 => {
                            typed.get_mut(field.typed_initializer).ty =
                                store.types.alloc(Type::TermRef {
                                    prefix: if mode == 3 {
                                        definitions.no_prefix
                                    } else {
                                        definitions.object_type
                                    },
                                    target: TermRefTarget::Symbol(if mode == 3 {
                                        template_parameter
                                    } else {
                                        parameter
                                    }),
                                })
                        }
                        5 => {
                            let TreeKind::Ident(ident) =
                                &mut typed.get_mut(field.typed_initializer).kind
                            else {
                                panic!()
                            };
                            ident.name = store.symbols.get(field.symbol).name;
                        }
                        6 => {
                            edges.0.remove(&(source, rhs));
                        }
                        7 => typed.get_mut(field.typed_initializer).position = None,
                        8 => store.symbols.get_mut(parameter).owner = Some(class),
                        9 => {
                            let TreeKind::ValDef(def) = &ast.get(parameter_tree).kind else {
                                panic!()
                            };
                            let TreeKind::Ident(ident) = &mut source_ast.get_mut(def.tpt).kind
                            else {
                                panic!()
                            };
                            ident.name = store
                                .types
                                .get(wrong_type)
                                .reference_symbol()
                                .map(|s| store.symbols.get(s).name)
                                .unwrap();
                        }
                        _ => unreachable!(),
                    }
                    let before = format!("{store:?}{typed:?}{source_ast:?}");
                    let candidate = ClassStatePicklePlan {
                        store,
                        definitions,
                        source_ast: &source_ast,
                        typed_ast: &typed,
                        source_index: index,
                        typed_bindings: &edges,
                        source: SourceMetadata {
                            id: source,
                            name: "C.scala".into(),
                        },
                        class,
                        class_tree: class_tree_for(ast, source, index, class),
                        constructor: constructor.clone(),
                        members: &members,
                    };
                    let error = candidate
                        .validate()
                        .err()
                        .expect("forged constructor input must fail");
                    assert!(
                        match mode {
                            0..=2 | 9 =>
                                matches!(error, PickleError::UnsupportedTypeReference { .. }),
                            3..=5 => matches!(
                                error,
                                PickleError::Unsupported {
                                    feature: UnsupportedFeature::UnsafeFieldInitializer,
                                    ..
                                }
                            ),
                            6 => matches!(
                                error,
                                PickleError::FieldInitializerBinding { actual: None, .. }
                            ),
                            7 => matches!(error, PickleError::FieldInitializerSpan { .. }),
                            8 => matches!(error, PickleError::Owner { .. }),
                            _ => false,
                        },
                        "{ty} mode {mode}: {error:?}"
                    );
                    assert_eq!(before, format!("{store:?}{typed:?}{source_ast:?}"));
                    *store.symbols.get_mut(parameter) = original_parameter.clone();
                    *store.symbols.get_mut(template_parameter) = original_template.clone();
                    *store.symbols.get_mut(constructor.symbol) = original_constructor.clone();
                }
            },
        );
    }
}

#[test]
fn non_int_primitive_inputs_do_not_expand_constructor_arity() {
    for ty in ["Boolean", "Long", "Float", "Double"] {
        let source = format!(
            "package example;class C(first: {ty},second: Int) {{private val value: {ty} = first}}"
        );
        with_numeric_field_plan(&source, |plan| {
            assert!(matches!(
                plan.validate(),
                Err(PickleError::Unsupported {
                    feature: UnsupportedFeature::PrimaryConstructorInput,
                    ..
                })
            ))
        });
    }
}
