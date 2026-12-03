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

#[test]
fn multi_int_match_arguments_compose_across_categories_receivers_and_slots() {
    for (ty, _, _) in super::if_call_arguments::TYPES {
        for expression in [
            SIMPLE.to_owned(),
            "x match {case 0 => this.seed;case 1 => value;case _ => value}".to_owned(),
            format!("({SIMPLE}):{ty}"),
            format!("if (other) ({SIMPLE}) else value"),
            "x match {case -2147483648 if flag => value;case 2147483647 if other => this.seed;case -32769 => value;case 32767 if !other => this.seed;case _ => value}".into(),
            format!("(x match {{case 0 => 65536;case 1 if flag => -1;case _ => x}}) match {{case -1 if (x match {{case 0 if flag => other;case 1 => !other;case _ => flag}}) => ({SIMPLE});case 65536 => value;case _ => this.seed}}"),
        ] {
            for injected in [false, true] {
                for style in 0..6 {
                    let text = source(ty, &expression, injected, style);
                    let output = emit(&text);
                    let again = emit(&text);
                    for (left, right) in output.classes().iter().zip(again.classes()) {
                        assert_eq!(left.classfile_bytes(), right.classfile_bytes());
                        assert_eq!(left.tasty_bytes(), right.tasty_bytes());
                    }
                }
            }
        }
        let text = source(ty, SIMPLE, false, 0)
            .replace(
                &format!("def accept(b: {ty}): {ty} = b"),
                &format!("def accept(b: {ty}): Unit = {{}}"),
            )
            .replace(&format!("target: Target): {ty}"), "target: Target): Unit");
        emit(&text);
    }
}
