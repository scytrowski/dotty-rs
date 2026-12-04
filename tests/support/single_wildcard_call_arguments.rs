use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2539);
const SIMPLE: &str = "x match {case _ => value}";

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}
fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "SingleWildcardArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn single_wildcard_arguments_preserve_original_ident_pattern_and_single_case() {
    use dotty_tasty::tasty::{CASEDEF_TAG, IDENT_TAG, RawTree, TastyFile};
    for (selector, _, _) in super::if_call_arguments::TYPES {
        // This exact expression replaces the identical negative in three older tables.
        let text = source(selector, "Int", SIMPLE, false, 0);
        emit(
            &text
                .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
                .replace(",target: Target", ""),
        );
        let output = emit(&text);
        let file =
            TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
        let index = file.ast_address_index().unwrap();
        let cases: Vec<_> = index
            .iter()
            .filter(|n| n.tag == CASEDEF_TAG)
            .map(|n| n.decode_case_def().unwrap())
            .collect();
        assert_eq!(cases.len(), 1);
        assert!(cases[0].guard.is_none());
        let RawTree::NatAst { tag, value, .. } = &cases[0].pattern else {
            panic!()
        };
        assert_eq!(*tag, IDENT_TAG);
        assert_eq!(file.render_name(*value).unwrap(), "_");
    }
    // Existing ascription, If and bitwise composition now admits the same match.
    for expression in [
        "((x match {case _=>x}):Int)",
        "if (flag) (x match {case _=>x}) else this.seed",
    ] {
        emit(&super::if_call_arguments::source(
            "Int", expression, false, 0,
        ));
    }
    emit(&super::int_mask_call_arguments::source(
        "Int",
        "(x match {case _=>x}) & 255",
        false,
        0,
    ));
}
