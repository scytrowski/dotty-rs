use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;

const SOURCE_ID: SourceId = SourceId::from_index(2501);
const TYPES: [(&str, &str, &str); 6] = [
    ("Int", "7", "I"),
    ("Boolean", "true", "Z"),
    ("Long", "9000000000L", "J"),
    ("Float", "-0.0f", "F"),
    ("Double", "4.9e-324", "D"),
    ("Unit", "()", "V"),
];

fn source(input: &str, output: &str, literal: &str, style: usize) -> String {
    let (constructor, field, params, receiver) = match style {
        0 | 1 => (
            "".into(),
            "",
            format!("target: Target,value: {input}"),
            "target",
        ),
        2 => (
            "".into(),
            "",
            format!("value: {input},target: Target"),
            "target",
        ),
        3 | 4 => (
            "(target: Target)".into(),
            "private val inner: Target = target;",
            format!("value: {input}"),
            "inner",
        ),
        5 => (
            "(target: Target)".into(),
            "private val inner: Target = target;",
            format!("unusedLong: Long,unusedDouble: Double,value: {input},unusedInt: Int"),
            "inner",
        ),
        _ => unreachable!(),
    };
    let constructor: String = constructor;
    let body = if [1, 4].contains(&style) {
        format!("({receiver}.accept(value))")
    } else {
        format!("{receiver}.accept(value)")
    };
    let target_body = if input == output { "value" } else { literal };
    format!(
        "package example;class Target {{def accept(value: {input}): {output} = {target_body}}};class Reader{constructor} {{{field}def call({params}): {output} = {body}}}"
    )
}

#[test]
fn unary_sibling_matrix_characterizes_the_existing_paired_boundary() {
    for (input, _, _) in &TYPES[..5] {
        for (output, literal, _) in TYPES {
            for style in 0..6 {
                assert!(
                    emit_paired_jvm_tasty_batch(
                        &source(input, output, literal, style),
                        "Unary.scala",
                        SOURCE_ID
                    )
                    .is_err()
                );
            }
        }
    }
}

#[test]
fn unary_sibling_tasty_records_one_exact_parameter_and_result() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty::tasty::*;
    for (input, _, _) in &TYPES[..5] {
        for (output, literal, _) in TYPES {
            for style in 0..6 {
                let source = source(input, output, literal, style);
                with_paired_jvm_tasty_batch_plan(&source, "Unary.scala", SOURCE_ID, |batch| {
                    let pickled = batch.classes[1].tasty_plan.pickle().unwrap();
                    let file = TastyFile::parse_and_validate_scala_3_9(pickled.bytes()).unwrap();
                    let index = file.ast_address_index().unwrap();
                    let names: Vec<_> = index
                        .iter()
                        .filter(|n| n.tag == SELECTIN_TAG)
                        .filter_map(|n| {
                            file.render_signed_name(n.decode_select_in().unwrap().name)
                                .unwrap()
                        })
                        .collect();
                    assert!(names.contains(&RenderedSignedName::Signed {
                        original: "accept".into(),
                        signature: RenderedNameSignature {
                            result: format!("scala.{output}"),
                            parameters: vec![RenderedParamSig::TermParameter(format!(
                                "scala.{input}"
                            ))]
                        }
                    }));
                })
                .unwrap_or_else(|e| panic!("{input}/{output}/{style}: {e:?}"));
            }
        }
    }
}
