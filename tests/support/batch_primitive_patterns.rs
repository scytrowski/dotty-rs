use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{emit_paired_jvm_tasty_batch, emit_paired_jvm_tasty_class};

const SOURCE_ID: SourceId = SourceId::from_index(2498);
const TYPES: [(&str, &str); 5] = [
    ("Int", "7"),
    ("Boolean", "true"),
    ("Long", "9000000000L"),
    ("Float", "-0.0f"),
    ("Double", "4.9e-324"),
];

#[test]
fn primitive_binders_emit_through_the_public_batch_api() {
    for (ty, literal) in TYPES {
        for pattern in [
            "value".into(),
            format!("value: {ty}"),
            format!("value @ (_: {ty})"),
            format!("value @ {literal}"),
        ] {
            let fallback = if pattern.ends_with(literal) {
                ";case _ => x"
            } else {
                ""
            };
            let source = format!(
                "package example;class Matcher {{def run(x: {ty}): {ty} = x match {{case {pattern} => value{fallback}}}}}"
            );
            emit_paired_jvm_tasty_class(&source, "Patterns.scala", SOURCE_ID).unwrap();
            let output = emit_paired_jvm_tasty_batch(
                &format!("{source};class Control {{def ready(): Int = 0}}"),
                "Patterns.scala",
                SOURCE_ID,
            )
            .unwrap();
            assert_eq!(output.classes().len(), 2);
        }
    }
}

#[test]
fn primitive_wildcards_already_emit_without_binder_evidence() {
    for (ty, _) in TYPES {
        let source = format!(
            "package example;class Matcher {{def run(x: {ty}): {ty} = x match {{case _: {ty} => x}}}};class Control {{}}"
        );
        assert_eq!(
            emit_paired_jvm_tasty_batch(&source, "Patterns.scala", SOURCE_ID)
                .unwrap()
                .classes()
                .len(),
            2
        );
    }
}

#[test]
fn batch_binders_retain_exact_source_typed_case_scope_and_symbol_identity() {
    use dotty::core::ast::TreeKind;
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    for (ty, _) in TYPES {
        let method = format!(
            "def run(x: {ty}, flag: Boolean): {ty} = x match {{case value: {ty} if flag => {{val saved: {ty} = value;saved}};case value @ (_: {ty}) => value}}"
        );
        let source = format!("package example;class First {{{method}}};class Second {{{method}}}");
        with_paired_jvm_tasty_batch_plan(&source, "Patterns.scala", SOURCE_ID, |batch| {
            let mut symbols = vec![];
            let mut scopes = vec![];
            for (class, paired) in batch.jvm_unit.classes.iter().zip(batch.classes) {
                let method = &class.methods[0];
                let plan = paired.tasty_plan.plan();
                let bindings = plan
                    .typed_bindings
                    .pattern_value_bindings(SOURCE_ID, method.method);
                assert_eq!(bindings.len(), 2);
                assert_eq!(
                    plan.typed_bindings
                        .local_value_bindings(SOURCE_ID, method.method)
                        .len(),
                    1
                );
                assert!(
                    plan.typed_bindings
                        .pattern_value_bindings(SourceId::from_index(2499), method.method)
                        .is_empty()
                );
                assert!(
                    method
                        .locals
                        .windows(2)
                        .all(|w| w[0].declaration.index() < w[1].declaration.index())
                );
                for binding in bindings {
                    let local = method
                        .locals
                        .iter()
                        .find(|l| l.symbol == binding.symbol)
                        .unwrap();
                    assert_eq!(local.declaration, binding.typed_declaration);
                    assert!(!local.mutable);
                    assert_eq!(
                        plan.typed_bindings.typed_at(SOURCE_ID, binding.source_tree),
                        Some(binding.typed_declaration)
                    );
                    let (scope, case) = local.pattern_case().unwrap();
                    assert_eq!(scope, binding.scope);
                    let TreeKind::CaseDef(case) = &plan.typed_ast.get(case).kind else {
                        panic!()
                    };
                    assert_eq!(case.pattern, binding.typed_declaration);
                    let symbol = plan.store.symbols.get(binding.symbol);
                    assert_eq!(symbol.owner, Some(method.method));
                    let scope = plan.store.scopes.get(scope);
                    assert_eq!(scope.owner, Some(method.method));
                    assert_eq!(scope.lookup_all(&symbol.name), &[binding.symbol]);
                    assert!(!symbols.contains(&binding.symbol));
                    assert!(!scopes.contains(&binding.scope));
                    symbols.push(binding.symbol);
                    scopes.push(binding.scope);
                }
            }
            assert_eq!(symbols.len(), 4);
        })
        .unwrap();
    }
}
