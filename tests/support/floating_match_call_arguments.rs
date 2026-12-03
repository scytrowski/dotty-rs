use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2530);

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}

fn simple(suffix: &str) -> String {
    format!(
        "x match {{case 0.0{suffix} | -0.0{suffix} if flag => this.seed;case -0.0{suffix} | 1.0{suffix} if other => value;case 1.5{suffix} => this.seed;case _ => value}}"
    )
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "FloatingMatchArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn floating_match_arguments_preserve_literal_bits_alternatives_and_guards() {
    use dotty_tasty::tasty::{
        ALTERNATIVE_TAG, CASEDEF_TAG, DOUBLECONST_TAG, FLOATCONST_TAG, RawTree, TastyFile,
    };
    for (selector, suffix) in [("Float", "f"), ("Double", "d")] {
        let expression = simple(suffix);
        let text = source(selector, "Int", &expression, false, 0);
        // The identical standalone expression is already accepted by both outputs.
        emit(
            &text
                .replace(&format!("target.accept(({expression}))"), &expression)
                .replace(",target: Target", ""),
        );
        let output = emit(&text);
        let file =
            TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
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
        for pattern in first.decode_alternative().unwrap().alternatives {
            let RawTree::Leaf(leaf) = pattern else {
                panic!()
            };
            assert_eq!(
                leaf.tag,
                if selector == "Float" {
                    FLOATCONST_TAG
                } else {
                    DOUBLECONST_TAG
                }
            );
        }
    }
}
