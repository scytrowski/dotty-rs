use super::if_call_arguments::TYPES;
use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2523);
const SIMPLE: &str = "x match {case 0 if flag => this.seed;case _ => value}";

fn source(ty: &str, expression: &str, injected: bool, style: usize) -> String {
    let low = match ty {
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
            &format!("private val key:Int=7;private val value:{ty} = {low};def call("),
        )
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "IntMatchArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn int_match_argument_preserves_the_integer_pattern_and_guard_in_tasty() {
    use dotty_tasty::tasty::{CASEDEF_TAG, INTCONST_TAG, RawTree, TastyFile};
    let output = emit(&source("Int", SIMPLE, false, 0));
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let index = file.ast_address_index().unwrap();
    let cases: Vec<_> = index
        .iter()
        .filter(|n| n.tag == CASEDEF_TAG)
        .map(|n| n.decode_case_def().unwrap())
        .collect();
    assert_eq!(cases.len(), 2);
    let RawTree::Leaf(pattern) = &cases[0].pattern else {
        panic!()
    };
    assert_eq!(pattern.tag, INTCONST_TAG);
    assert!(cases[0].guard.is_some());
    assert!(cases[1].guard.is_none());
}

fn forms(ty: &str) -> Vec<String> {
    vec![
        "x match {case 0 => this.seed;case _ => value}".into(),
        "key match {case -2147483648 => value;case _ => this.seed}".into(),
        "(x & 255) match {case 255 if flag => this.seed;case _ => value}".into(),
        "(x:Int) match {case 2147483647 if other => value;case _ => this.seed}".into(),
        format!("((x + key) match {{case -1 => this.seed;case _ => value}}):{ty}"),
        "x match {case -2147483648 if flag => (key match {case 32768 if other => this.seed;case _ => value});case _ => value}".into(),
        "x match {case 65536 if (other match {case true => flag;case _ => !flag}) => this.seed;case _ => value}".into(),
        "(flag match {case true => x;case _ => key}) match {case 128 if !other => this.seed;case _ => value}".into(),
    ]
}

#[test]
fn int_match_arguments_compose_across_categories_receivers_and_slots() {
    for (ty, _, _) in TYPES {
        for expression in forms(ty) {
            for injected in [false, true] {
                for style in 0..6 {
                    emit(&source(ty, &expression, injected, style));
                }
            }
        }
        for expression in [format!("if (other) ({SIMPLE}) else this.seed"),
            "x match {case 0 if (if (flag) other else !other) => (if (other) this.seed else value);case _ => value}".into()] {
            emit(&source(ty, &expression, false, 0));
        }
    }
}
