use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2525);
const SIMPLE: &str = "x match {case 0 if flag => this.seed;case 0 => value;case 65536 if other => this.seed;case _ => value}";

fn source(ty: &str, expression: &str, injected: bool, style: usize) -> String {
    let value = match ty {
        "Int" => "-2147483648",
        "Boolean" => "false",
        "Long" => "-9223372036854775808L",
        "Float" => "-0.0f",
        "Double" => "-0.0d",
        _ => unreachable!(),
    };
    super::if_call_arguments::source(ty, expression, injected, style)
        .replace(&format!("x: {ty}"), "x: Int")
        .replace(
            "def call(",
            &format!("private val value:{ty} = {value};def call("),
        )
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "MultiIntMatchArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn multi_int_match_arguments_preserve_ordered_patterns_and_guards() {
    use dotty_tasty::tasty::{CASEDEF_TAG, TastyFile};
    let text = source("Int", SIMPLE, false, 0);
    // The identical standalone expression is already supported by both producers.
    emit(
        &text
            .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
            .replace(",target: Target", ""),
    );
    let output = emit(&text);
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let cases: Vec<_> = file
        .ast_address_index()
        .unwrap()
        .iter()
        .filter(|n| n.tag == CASEDEF_TAG)
        .map(|n| n.decode_case_def().unwrap().guard.is_some())
        .collect();
    assert_eq!(cases, [true, false, true, false]);
}
