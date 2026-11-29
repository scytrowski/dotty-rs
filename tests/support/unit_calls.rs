use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{PairedArtifactError, emit_paired_jvm_tasty_class};
use dotty::jvm_tasty_plan::PairedPlanError;
use dotty_jvm_tasty_contract::JvmTastyContractError;
use dotty_tasty_pickler::PickleError;

#[test]
fn same_class_unit_calls_currently_reject_at_tasty_body_validation() {
    for methods in [
        "def sink(): Unit = (); def f(): Unit = sink()",
        "def sink(x: Long): Unit = (); def f(x: Long): Unit = this.sink(x)",
        "def f(b: Boolean): Unit = if b then () else ()",
    ] {
        let error = emit_paired_jvm_tasty_class(
            &format!("package example; class UnitCalls {{{methods}}}"),
            "UnitCalls.scala",
            SourceId::from_index(2487),
        )
        .unwrap_err();
        assert!(
            matches!(
                error,
                PairedArtifactError::Plan(PairedPlanError::Contract(
                    JvmTastyContractError::TastyPlan(PickleError::BodyType { .. })
                ))
            ),
            "{methods}: {error:?}"
        );
    }
}

#[test]
fn pinned_unit_call_reference_retains_complete_selected_methods() {
    let oracle = include_str!("../fixtures/jvm_tasty_unit_calls/oracle.txt");
    for name in ["forward", "ordered", "noarg", "choose", "returned"] {
        assert!(oracle.contains(&format!("def {name}(")), "{name}");
    }
}
