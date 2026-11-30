use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;

const SOURCE_ID: SourceId = SourceId::from_index(2502);
const TYPES: [(&str, &str, &str); 6] = [
    ("Int", "7", "I"),
    ("Boolean", "true", "Z"),
    ("Long", "9000000000L", "J"),
    ("Float", "-0.0f", "F"),
    ("Double", "4.9e-324", "D"),
    ("Unit", "()", "V"),
];

fn source(left: &str, right: &str, output: &str, literal: &str, style: usize) -> String {
    let (constructor, field, params, receiver) = match style {
        0 => (
            "",
            "",
            format!("target: Target,left: {left},right: {right}"),
            "target",
        ),
        1 => (
            "",
            "",
            format!("left: {left},target: Target,right: {right}"),
            "target",
        ),
        2 => (
            "",
            "",
            format!("left: {left},right: {right},target: Target"),
            "target",
        ),
        3 | 4 => (
            "(target: Target)",
            "private val inner: Target = target;",
            format!("left: {left},right: {right}"),
            "inner",
        ),
        5 => (
            "(target: Target)",
            "private val inner: Target = target;",
            format!(
                "noiseLong: Long,left: {left},noiseDouble: Double,right: {right},noiseInt: Int"
            ),
            "inner",
        ),
        _ => unreachable!(),
    };
    let call = format!("{receiver}.accept(left,right)");
    let body = if style == 4 {
        format!("({call})")
    } else {
        call
    };
    let target_body = if right == output { "right" } else { literal };
    format!(
        "package example;class Target {{def accept(left: {left},right: {right}): {output} = {target_body}}};class Reader{constructor} {{{field}def call({params}): {output} = {body}}}"
    )
}

#[test]
fn binary_sibling_missing_paired_support_is_reproduced() {
    assert_eq!(TYPES.len(), 6);
    for style in 0..6 {
        assert!(
            emit_paired_jvm_tasty_batch(
                &source("Int", "Long", "Long", "0L", style),
                "Binary.scala",
                SOURCE_ID
            )
            .is_err()
        );
    }
}

#[test]
fn existing_unary_artifact_fingerprints_are_frozen_before_binary_support() {
    for style in 0..6 {
        let output = emit_paired_jvm_tasty_batch(
            &super::unary_sibling_calls::source("Long", "Double", "4.9e-324", style),
            "Unary.scala",
            SourceId::from_index(2501),
        )
        .unwrap();
        let hash = output
            .classes()
            .iter()
            .flat_map(|p| p.classfile_bytes().iter().chain(p.tasty_bytes()))
            .fold(0xcbf29ce484222325u64, |h, b| {
                (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
            });
        assert_eq!(
            hash,
            [
                0xb731fdb13b56fc2d,
                0xb731fdb13b56fc2d,
                0x65b39b132e1ede3b,
                0x1888fccd34bc9b71,
                0x1888fccd34bc9b71,
                0x4aab2ad695f800d9
            ][style]
        );
    }
}

#[test]
fn binary_sibling_tasty_has_two_ordered_parameters_in_all_900_source_forms() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty::tasty::*;
    for (left, _, _) in &TYPES[..5] {
        for (right, _, _) in &TYPES[..5] {
            for (output, literal, _) in TYPES {
                for style in 0..6 {
                    with_paired_jvm_tasty_batch_plan(
                        &source(left, right, output, literal, style),
                        "Binary.scala",
                        SOURCE_ID,
                        |batch| {
                            let pickled = batch.classes[1].tasty_plan.pickle().unwrap();
                            let file =
                                TastyFile::parse_and_validate_scala_3_9(pickled.bytes()).unwrap();
                            let names: Vec<_> = file
                                .ast_address_index()
                                .unwrap()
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
                                    parameters: vec![
                                        RenderedParamSig::TermParameter(format!("scala.{left}")),
                                        RenderedParamSig::TermParameter(format!("scala.{right}"))
                                    ],
                                }
                            }));
                        },
                    )
                    .unwrap_or_else(|e| panic!("{left}/{right}/{output}/{style}: {e:?}"));
                }
            }
        }
    }
}
