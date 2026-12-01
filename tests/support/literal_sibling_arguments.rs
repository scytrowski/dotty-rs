use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;

const SOURCE_ID: SourceId = SourceId::from_index(2503);
const LITERALS: [(&str, &[&str]); 5] = [
    (
        "Int",
        &[
            "0",
            "5",
            "6",
            "127",
            "128",
            "32767",
            "32768",
            "-2147483648",
            "2147483647",
            "0xffffffff",
            "1_000",
        ],
    ),
    ("Boolean", &["false", "true"]),
    (
        "Long",
        &[
            "0L",
            "1L",
            "-9223372036854775808L",
            "9223372036854775807L",
            "4294967297L",
        ],
    ),
    (
        "Float",
        &["0.0f", "-0.0f", "1.0f", "2.0f", "1.4e-45f", "3.4028235e38f"],
    ),
    (
        "Double",
        &[
            "0.0d",
            "-0.0d",
            "1.0d",
            "4.9e-324",
            "1.7976931348623157e308d",
        ],
    ),
];

fn source(ty: &str, literal: &str, style: usize) -> String {
    let (constructor, field, params, receiver) = if style == 0 {
        (
            "(target: Target)",
            "private val inner: Target = target;",
            format!("value: {ty}"),
            "inner",
        )
    } else {
        ("", "", format!("target: Target,value: {ty}"), "target")
    };
    let (callee, args, result) = match style {
        0 | 1 => (format!("value: {ty}"), literal.to_string(), "value"),
        2 => (
            format!("left: {ty},right: {ty}"),
            format!("{literal},value"),
            "right",
        ),
        3 => (
            format!("left: {ty},right: {ty}"),
            format!("value,{literal}"),
            "right",
        ),
        4 => (
            format!("left: {ty},right: {ty}"),
            format!("{literal},{literal}"),
            "right",
        ),
        _ => unreachable!(),
    };
    format!(
        "package example;class Target {{def accept({callee}): {ty} = {result}}};class Reader{constructor} {{{field}def call({params}): {ty} = {receiver}.accept({args})}}"
    )
}

#[test]
fn literal_arguments_reproduce_all_145_paired_rejections() {
    for (ty, literals) in LITERALS {
        for literal in literals {
            for style in 0..5 {
                assert!(
                    emit_paired_jvm_tasty_batch(
                        &source(ty, literal, style),
                        "Literals.scala",
                        SOURCE_ID
                    )
                    .is_err()
                );
            }
        }
    }
}

#[test]
fn binary_formal_argument_artifacts_are_frozen_before_literal_support() {
    for style in 0..6 {
        let source =
            super::binary_sibling_calls::source("Long", "Double", "Double", "4.9e-324", style);
        let output =
            emit_paired_jvm_tasty_batch(&source, "Binary.scala", SourceId::from_index(2502))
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
                0x359dc7cf3a7489dd,
                0x6ef8c25dac3527d5,
                0xa23a46b69a5ccb00,
                0x926220a261af0724,
                0x926220a261af0724,
                0x378cf097c9edd019
            ][style]
        );
    }
}

#[test]
fn literal_arguments_pickle_exact_values_in_all_145_research_forms() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty::tasty::TastyFile;
    for (ty, literals) in LITERALS {
        for literal in literals {
            for style in 0..5 {
                with_paired_jvm_tasty_batch_plan(
                    &source(ty, literal, style),
                    "Literals.scala",
                    SOURCE_ID,
                    |batch| {
                        let output = batch.classes[1].tasty_plan.pickle().unwrap();
                        TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
                    },
                )
                .unwrap_or_else(|e| panic!("{ty}/{literal}/{style}: {e:?}"));
            }
        }
    }
}
