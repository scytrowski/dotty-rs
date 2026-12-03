use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2528);
const SIMPLE: &str = "x match {case 0L | -9223372036854775808L if flag => this.seed;case 4294967296L | 0L if other => value;case 9223372036854775807L => this.seed;case _ => value}";

fn source(ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", "x: Long")
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "LongMatchArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn long_match_arguments_preserve_full_width_patterns_alternatives_and_guards() {
    use dotty_tasty::tasty::{
        ALTERNATIVE_TAG, CASEDEF_TAG, LONGCONST_TAG, RawTree, TastyFile, TermValue,
    };
    let text = source("Int", SIMPLE, false, 0);
    emit(
        &text
            .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
            .replace(",target: Target", ""),
    );
    let output = emit(&text);
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let index = file.ast_address_index().unwrap();
    assert_eq!(index.iter().filter(|n| n.tag == ALTERNATIVE_TAG).count(), 2);
    let cases: Vec<_> = index
        .iter()
        .filter(|n| n.tag == CASEDEF_TAG)
        .map(|n| n.decode_case_def().unwrap())
        .collect();
    assert_eq!(
        cases.iter().map(|c| c.guard.is_some()).collect::<Vec<_>>(),
        [true, true, false, false]
    );
    let RawTree::LengthNode(first) = &cases[0].pattern else {
        panic!()
    };
    let values: Vec<_> = first
        .decode_alternative()
        .unwrap()
        .alternatives
        .iter()
        .map(|p| {
            let RawTree::Leaf(p) = p else { panic!() };
            assert_eq!(p.tag, LONGCONST_TAG);
            let TermValue::LongInt(value) = p.value else {
                panic!()
            };
            value
        })
        .collect();
    assert_eq!(values, [0, i64::MIN]);
}
