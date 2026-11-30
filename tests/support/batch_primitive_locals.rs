use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{emit_paired_jvm_tasty_batch, emit_paired_jvm_tasty_class};

const SOURCE_ID: SourceId = SourceId::from_index(2497);

#[test]
fn ordinary_primitive_locals_emit_through_the_public_batch_api() {
    for ty in ["Int", "Boolean", "Long", "Float", "Double"] {
        for body in [
            format!("{{val result: {ty} = x;result}}"),
            format!("{{val first: {ty} = x;var result: {ty} = first;result = x;result}}"),
        ] {
            let source = format!("package example;class Local {{def run(x: {ty}): {ty} = {body}}}");
            emit_paired_jvm_tasty_class(&source, "Local.scala", SOURCE_ID).unwrap();
            let result = emit_paired_jvm_tasty_batch(
                &format!("{source};class Control {{def ready(): Int = 0}}"),
                "Local.scala",
                SOURCE_ID,
            );
            assert_eq!(result.unwrap().classes().len(), 2);
        }
    }
}

#[test]
fn primitive_single_declaration_blocks_do_not_require_reference_factory_receipts() {
    for (ty, literal) in [
        ("Int", "7"),
        ("Boolean", "true"),
        ("Long", "9000000000L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        for kind in ["val", "var"] {
            for annotation in [format!(": {ty}"), String::new()] {
                for result in [ty, "Unit"] {
                    let source = format!(
                        "package example;class Local {{def run(): {result} = {{{kind} value{annotation} = {literal};value}}}};class Control {{def ready(): Int = 0}}"
                    );
                    emit_paired_jvm_tasty_batch(&source, "Local.scala", SOURCE_ID)
                        .unwrap_or_else(|error| panic!("{source}: {error:?}"));
                }
            }
        }
    }
}

#[test]
fn primitive_blocks_still_reject_unsupported_sibling_initializers() {
    let source = "package example;class Other {def get(): Long = 1L};class Local {def run(other: Other): Long = {val value: Long = other.get();value}}";
    let error = emit_paired_jvm_tasty_batch(source, "Local.scala", SOURCE_ID).unwrap_err();
    assert!(
        format!("{error:?}").contains("TastyPlan(Unsupported { feature: BodyExpression,"),
        "{error:?}"
    );
}

#[test]
fn batch_locals_retain_exact_typer_declarations_symbols_scopes_and_mutability() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    for ty in ["Int", "Boolean", "Long", "Float", "Double"] {
        let source = format!(
            "package example;class Local {{def run(x: {ty}): {ty} = {{val first = x;var result = first;result = x;result}}}};class Control {{def run(x: {ty}): {ty} = {{val first = x;first}}}}"
        );
        with_paired_jvm_tasty_batch_plan(&source, "Local.scala", SOURCE_ID, |batch| {
            for (class, paired) in batch.jvm_unit.classes.iter().zip(batch.classes) {
                let method = &class.methods[0];
                let tasty = paired.tasty_plan.plan();
                let bindings = tasty
                    .typed_bindings
                    .local_value_bindings(SOURCE_ID, method.method);
                assert_eq!(bindings.len(), method.locals.len());
                for (binding, local) in bindings.iter().zip(&method.locals) {
                    assert_eq!(binding.symbol, local.symbol);
                    assert_eq!(binding.typed_declaration, local.declaration);
                    assert_eq!(
                        tasty
                            .typed_bindings
                            .typed_at(SOURCE_ID, binding.source_tree),
                        Some(local.declaration)
                    );
                    assert_eq!(
                        tasty.store.symbols.get(local.symbol).owner,
                        Some(method.method)
                    );
                    assert!(
                        tasty
                            .store
                            .scopes
                            .get(binding.scope)
                            .entered_symbols()
                            .any(|symbol| symbol == binding.symbol)
                    );
                    assert_eq!(
                        local.mutable,
                        tasty
                            .store
                            .symbols
                            .get(local.symbol)
                            .flags
                            .contains(dotty::core::SymbolFlags::MUTABLE)
                    );
                }
                assert!(!method.locals[0].mutable);
                if method.locals.len() == 2 {
                    assert!(method.locals[1].mutable);
                }
            }
            assert_ne!(
                batch.jvm_unit.classes[0].methods[0].locals[0].symbol,
                batch.jvm_unit.classes[1].methods[0].locals[0].symbol
            );
        })
        .unwrap();
    }
}
