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

#[test]
fn int_alternative_arguments_compose_across_categories_receivers_and_slots() {
    for (ty, _, _) in super::if_call_arguments::TYPES {
        for expression in [
            SIMPLE.to_owned(),
            "x match {case 0 | 1 if flag => this.seed;case _ => value}".to_owned(),
            "x match {case 0 => this.seed;case 1 | 2 => value;case _ => value}".to_owned(),
            "x match {case (0) | (-1) if flag => this.seed;case 65536 | 0 if other => value;case _ => this.seed}".to_owned(),
            format!("(if (other) ({SIMPLE}) else value):{ty}"),
            format!("(x match {{case 0 | 1 => 65536;case _ => x}}) match {{case 65536 | -1 if (x match {{case 0 | 1 if flag => other;case _ => flag}}) => ({SIMPLE});case _ => value}}"),
        ] {
            for injected in [false,true] {
                for style in 0..6 {
                    let text=source(ty,&expression,injected,style);
                    let output=emit(&text);let again=emit(&text);
                    for (left,right) in output.classes().iter().zip(again.classes()) {
                        assert_eq!(left.classfile_bytes(),right.classfile_bytes());
                        assert_eq!(left.tasty_bytes(),right.tasty_bytes());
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
