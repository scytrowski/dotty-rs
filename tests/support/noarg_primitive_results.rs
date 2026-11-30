use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;

const SOURCE_ID: SourceId = SourceId::from_index(2500);
const RESULTS: [(&str, &str); 6] = [
    ("Int", "7"),
    ("Boolean", "true"),
    ("Long", "9000000000L"),
    ("Float", "-0.0f"),
    ("Double", "4.9e-324"),
    ("Unit", "()"),
];

fn source(ty: &str, literal: &str, style: usize) -> String {
    let (constructor, field, parameters, receiver) = match style {
        0 | 1 => ("", "", "target: Target", "target"),
        2 | 3 => (
            "(target: Target)",
            "private val inner: Target = target;",
            "",
            "inner",
        ),
        4 => (
            "(target: Target)",
            "private val inner: Target = target;",
            "unused: Int",
            "inner",
        ),
        5 => (
            "(target: Target)",
            "private val inner: Target = target;",
            "unused: Long",
            "inner",
        ),
        6 => (
            "(target: Target)",
            "private val inner: Target = target;",
            "i: Int, b: Boolean, l: Long, f: Float, d: Double",
            "inner",
        ),
        _ => unreachable!(),
    };
    let body = if [1, 3].contains(&style) {
        format!("({receiver}.get())")
    } else {
        format!("{receiver}.get()")
    };
    format!(
        "package example;class Target {{def get(): {ty} = {literal}}};class Reader{constructor} {{{field}def read({parameters}): {ty} = {body}}}"
    )
}

#[test]
fn noarg_result_matrix_characterizes_the_existing_paired_boundary() {
    for (ty, literal) in RESULTS {
        for style in 0..7 {
            let result = emit_paired_jvm_tasty_batch(
                &source(ty, literal, style),
                "Results.scala",
                SOURCE_ID,
            );
            assert_eq!(
                result.is_ok(),
                ["Int", "Boolean"].contains(&ty),
                "{ty}, style {style}: {result:?}"
            );
        }
    }
}

#[test]
fn noarg_tasty_selections_preserve_exact_result_and_owner() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty::tasty::*;
    for (ty, literal) in RESULTS {
        for style in 0..7 {
            with_paired_jvm_tasty_batch_plan(
                &source(ty, literal, style),
                "Results.scala",
                SOURCE_ID,
                |batch| {
                    let validated = batch.classes[1].tasty_plan.plan().validate().unwrap();
                    let output = validated.pickle().unwrap();
                    let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
                    let index = file.ast_address_index().unwrap();
                    let signed: Vec<_> = index
                        .iter()
                        .filter(|n| n.tag == SELECTIN_TAG)
                        .filter_map(|n| {
                            file.names()
                                .render_signed_name(n.decode_select_in().unwrap().name)
                                .unwrap()
                        })
                        .collect();
                    assert!(
                        signed.contains(&RenderedSignedName::Signed {
                            original: "get".into(),
                            signature: RenderedNameSignature {
                                result: format!("scala.{ty}"),
                                parameters: vec![],
                            }
                        }),
                        "{ty}: {signed:?}"
                    );
                },
            )
            .unwrap();
        }
    }
}
