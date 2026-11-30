use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{emit_paired_jvm_tasty_batch, emit_paired_jvm_tasty_class};

const SOURCE_ID: SourceId = SourceId::from_index(2497);

#[test]
fn ordinary_primitive_locals_reproduce_the_public_batch_boundary() {
    for ty in ["Int", "Boolean", "Long", "Float", "Double"] {
        for (i, body) in [
            format!("{{val result: {ty} = x;result}}"),
            format!("{{val first: {ty} = x;var result: {ty} = first;result = x;result}}"),
        ]
        .into_iter()
        .enumerate()
        {
            let source = format!("package example;class Local {{def run(x: {ty}): {ty} = {body}}}");
            emit_paired_jvm_tasty_class(&source, "Local.scala", SOURCE_ID).unwrap();
            let result = emit_paired_jvm_tasty_batch(
                &format!("{source};class Control {{def ready(): Int = 0}}"),
                "Local.scala",
                SOURCE_ID,
            );
            if i == 0 {
                let error = result.unwrap_err();
                assert!(
                    format!("{error:?}")
                        .contains("reference-local initializer has no planned helper receipt"),
                    "{error:?}"
                );
            } else {
                assert_eq!(result.unwrap().classes().len(), 2);
            }
        }
    }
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
