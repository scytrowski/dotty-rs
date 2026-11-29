use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_class;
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
