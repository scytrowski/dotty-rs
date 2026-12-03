use super::if_call_arguments::{TYPES, source};
use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2521);
const SIMPLE: &str = "flag match {case true if other => x;case _ => this.seed}";

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "GuardedArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn guarded_match_argument_preserves_the_original_case_guard_in_tasty() {
    use dotty_tasty::tasty::{CASEDEF_TAG, TastyFile};
    let output = emit(&source("Int", SIMPLE, false, 0));
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let cases: Vec<_> = file
        .ast_address_index()
        .unwrap()
        .iter()
        .filter(|node| node.tag == CASEDEF_TAG)
        .map(|node| node.decode_case_def().unwrap().guard.is_some())
        .collect();
    assert_eq!(cases, [true, false]);
}

fn forms(ty: &str) -> Vec<String> {
    vec![
        "flag match {case true => x;case _ => this.seed}".into(),
        "flag match {case false => this.seed;case _ => x}".into(),
        SIMPLE.into(),
        "flag match {case false if !other => this.seed;case _ => x}".into(),
        format!("({SIMPLE}):{ty}"),
        "flag match {case true if other => (other match {case false if flag => x;case _ => this.seed});case _ => x}".into(),
        "flag match {case true if (other match {case true => flag;case _ => !flag}) => x;case _ => this.seed}".into(),
        "(flag match {case true if other => true;case _ => false}) match {case false if !other => this.seed;case _ => x}".into(),
    ]
}

#[test]
fn guarded_match_arguments_compose_across_categories_receivers_and_slots() {
    for (ty, _, _) in TYPES {
        for expression in forms(ty) {
            for injected in [false, true] {
                for style in 0..6 {
                    emit(&source(ty, &expression, injected, style));
                }
            }
        }
        for expression in [format!("if (other) ({SIMPLE}) else x"),
            "flag match {case true if (if (flag) other else !other) => (if (other) x else this.seed);case _ => x}".into()] {
            emit(&source(ty, &expression, false, 0));
        }
    }
}
