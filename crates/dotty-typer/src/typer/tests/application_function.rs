use super::*;

fn recovered(text: &str) -> NamedTestUnit {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let source = SourceId::from_index(11);
    let parsed = dotty_parser::parse_compilation_unit(
        SourceText::new(text).unwrap(),
        source,
        ContextualScanner::new(text).unwrap(),
        &mut store.names,
    );
    assert!(!parsed.diagnostics.is_empty());
    let mut packages = Packages::new();
    let outcome = dotty_namer::name_compilation_unit_with_diagnostics(
        &parsed.ast,
        parsed.root,
        source,
        "Prefix.scala",
        dotty_namer::SourceParseStatus::Recovered,
        &mut store,
        &mut packages,
    )
    .unwrap();
    let dotty_namer::NamingOutcome::Named { index, .. } = outcome else {
        panic!("recovered declarations")
    };
    (parsed, store, packages, defs, *index, source)
}

#[test]
fn a_function_probe_preserves_contextual_clauses_and_does_not_type_missing_operands() {
    let text = "def add(a: Int)(using n: Int): Int = a + n; def run(): Int = add(7)(using ";
    let (parsed, mut store, packages, defs, index, source) = recovered(text);
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let TreeKind::Apply(call) = &parsed.ast.get(rhs).kind else {
        panic!()
    };
    let missing = call.args[0];
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let ctx = typer.expression_context_for(run).unwrap();
    let function = typer.type_application_function(rhs, ctx).unwrap();
    let callable = typer
        .widen_expression_type(typer.typed_ast().get(function).ty)
        .unwrap();
    let Type::Method(method) = typer.store().types.get(callable) else {
        panic!()
    };
    assert_eq!(
        (method.kind, method.params.len(), method.params[0].ty),
        (MethodKind::Contextual, 1, defs.int)
    );
    assert!(typer.source_typed_index().get(source, missing).is_none());
    assert!(typer.source_typed_index().get(source, rhs).is_none());
    assert_eq!(
        typer.source_typed_index().get(source, call.function),
        Some(function)
    );
}

#[test]
fn a_bad_completed_clause_returns_its_typed_error_and_rolls_back() {
    let (parsed, mut store, packages, defs, index, source) =
        recovered("def add(a: Int)(using n: Int): Int = a; def run(): Int = add(false)(using ");
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let ctx = typer.expression_context_for(run).unwrap();
    let before = typer.store().checkpoint();
    let mappings = format!("{:?}", typer.source_typed_index());
    assert!(
        matches!(typer.type_application_function(rhs,ctx),Err(TyperError::ApplicationArgumentTypeMismatch {argument_index:0,expected,actual,..}) if expected==defs.int && actual==defs.boolean)
    );
    assert_eq!(typer.store().checkpoint(), before);
    assert_eq!(format!("{:?}", typer.source_typed_index()), mappings);
}

#[test]
fn the_probe_retains_explicit_and_prior_inferred_substitutions() {
    for (call, origin) in [
        ("keep[Int](", dotty_core::TypeArgumentOrigin::Explicit),
        ("keep(7)(", dotty_core::TypeArgumentOrigin::Inferred),
    ] {
        let text = format!("def keep[T](a: T)(b: T): T = a; def run(): Int = {call}");
        let (parsed, mut store, packages, defs, index, source) = recovered(&text);
        let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
        let chain =
            dotty_core::ast::SourceApplicationChain::capture(&parsed.ast, source, rhs).unwrap();
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        let ctx = typer.expression_context_for(run).unwrap();
        let function = typer.type_application_function(rhs, ctx).unwrap();
        let remaining = typer
            .widen_expression_type(typer.typed_ast().get(function).ty)
            .unwrap();
        let Type::Method(method) = typer.store().types.get(remaining) else {
            panic!()
        };
        assert_eq!(method.params[0].ty, defs.int);
        let callee = typer
            .source_typed_index()
            .get(source, chain.function())
            .unwrap();
        let substitution = typer
            .source_typed_index()
            .method_instantiation(callee)
            .unwrap();
        assert_eq!(substitution.origin, origin);
        assert_eq!(&*substitution.arguments, &[defs.int]);
        assert!(typer.source_typed_index().get(source, rhs).is_none());
    }
}

#[test]
fn withheld_inference_blocks_same_source_dependencies_without_typing_the_bad_body() {
    let (parsed, mut store, packages, defs, mut index, source) =
        recovered("def editing() = missing( ; def answer() = editing(); def good(): Int = 7");
    let (editing, body) = method_definition_and_rhs(&parsed, &store, &index, source, "editing");
    let (answer, _) = method_definition_and_rhs(&parsed, &store, &index, source, "answer");
    assert!(index.mark_body_unavailable(editing));
    assert!(index.mark_body_unavailable(editing));
    let before = store.checkpoint();
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    assert!(
        matches!(typer.try_complete_signature(answer,|_|false),Err(TyperError::MemberTypeUnavailable {symbol}) if symbol==editing)
    );
    assert_eq!(
        typer
            .try_complete_signature(answer, |id| id == editing)
            .unwrap(),
        SignatureCompletion::BlockedOn(editing)
    );
    assert_eq!(typer.store().checkpoint(), before);
    assert!(typer.source_typed_index().get(source, body).is_none());
}

#[test]
fn a_withheld_body_still_exposes_its_declared_signature() {
    let (parsed, mut store, packages, defs, mut index, source) =
        recovered("def editing(): Int = missing(");
    let (editing, body) = method_definition_and_rhs(&parsed, &store, &index, source, "editing");
    assert!(index.mark_body_unavailable(editing));
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let ty = typer.complete_symbol(editing).unwrap();
    assert!(matches!(typer.store().types.get(ty),Type::Method(m) if m.result==defs.int));
    assert!(typer.source_typed_index().get(source, body).is_none());
}

#[test]
fn a_missing_closer_cannot_bypass_a_withheld_body_through_direct_typing() {
    let (parsed, mut store, packages, defs, mut index, source) =
        recovered("def value(n: Int): Int = n; def editing(): Int = value(7");
    let (editing, body) = method_definition_and_rhs(&parsed, &store, &index, source, "editing");
    let SourceDefinition::Canonical { tree, .. } = index.definition_of(editing).unwrap() else {
        panic!()
    };
    assert!(index.mark_body_unavailable(editing));
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    typer.complete_symbol(editing).unwrap();
    let before = typer.store().checkpoint();
    assert!(
        matches!(typer.type_method_definition(tree), Err(TyperError::SourceBodyUnavailable { symbol }) if symbol == editing)
    );
    assert_eq!(typer.store().checkpoint(), before);
    assert!(typer.source_typed_index().get(source, body).is_none());
}

#[test]
fn primary_constructor_prefix_retains_explicit_substitution_without_typing_operands() {
    let (parsed, mut store, packages, defs, index, source) =
        parse_and_name("class Box[T](val value: T); def run(): Any = new Box[Int](missing)");
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let context = typer.expression_context_for(run).unwrap();
    let callee = typer.type_application_function(rhs, context).unwrap();
    let evidence = typer
        .source_typed_index()
        .constructor_instantiation(callee)
        .unwrap();
    assert_eq!(evidence.origin, dotty_core::TypeArgumentOrigin::Explicit);
    assert_eq!(&*evidence.arguments, &[defs.int]);
    let Type::Method(method) = typer.store().types.get(evidence.callable) else {
        panic!()
    };
    assert_eq!(method.params[0].ty, defs.int);
    assert!(typer.source_typed_index().get(source, rhs).is_none());
}

#[test]
fn raw_generic_constructor_prefix_cannot_infer_from_unchecked_operands() {
    let (parsed, mut store, packages, defs, index, source) =
        parse_and_name("class Box[T](val value: T); def run(): Any = new Box(7)");
    let (run, rhs) = method_definition_and_rhs(&parsed, &store, &index, source, "run");
    let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
    let context = typer.expression_context_for(run).unwrap();
    let before = typer.store().checkpoint();
    assert!(matches!(
        typer.type_application_function(rhs, context),
        Err(TyperError::ConstructorTargetGenericArityMismatch {
            expected: 1,
            actual: 0,
            ..
        })
    ));
    assert_eq!(typer.store().checkpoint(), before);
    assert!(typer.source_typed_index().is_empty());
}
