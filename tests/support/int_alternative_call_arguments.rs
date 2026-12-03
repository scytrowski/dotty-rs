use super::multi_int_match_call_arguments::source;
use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2526);
const SIMPLE: &str = "x match {case (0 | -2147483648) | 0 if flag => this.seed;case 0 | 65536 if other => value;case 2147483647 => this.seed;case _ => value}";

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "IntAlternativeArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn int_alternative_arguments_preserve_nested_patterns_order_and_guards() {
    use dotty_tasty::tasty::{ALTERNATIVE_TAG, CASEDEF_TAG, TastyFile};
    let text = source("Int", SIMPLE, false, 0);
    emit(
        &text
            .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
            .replace(",target: Target", ""),
    );
    let output = emit(&text);
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let index = file.ast_address_index().unwrap();
    assert_eq!(index.iter().filter(|n| n.tag == ALTERNATIVE_TAG).count(), 3);
    let cases: Vec<_> = index
        .iter()
        .filter(|n| n.tag == CASEDEF_TAG)
        .map(|n| n.decode_case_def().unwrap().guard.is_some())
        .collect();
    assert_eq!(cases, [true, true, false, false]);
}
