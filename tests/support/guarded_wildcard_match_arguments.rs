use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2536);

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "GuardedWildcardMatches.scala",
        SOURCE_ID,
    )
    .unwrap()
}

const SIMPLE: &str =
    "x match {case _ if flag => this.seed;case _ if other => value;case _ => this.seed}";

#[test]
fn guarded_wildcard_match_arguments_preserve_patterns_guards_and_order() {
    use dotty_tasty::tasty::{CASEDEF_TAG, IDENT_TAG, RawTree, TastyFile};
    for (selector, _, _) in super::if_call_arguments::TYPES {
        let text = source(selector, "Int", SIMPLE, false, 0);
        emit(
            &text
                .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
                .replace(",target: Target", ""),
        );
        // This exact expression was a guarded-typed sprint rejection.
        emit(&source(
            selector,
            "Int",
            "x match {case _ if flag => this.seed;case _ => value}",
            false,
            0,
        ));
        let output = emit(&text);
        let file =
            TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
        let index = file.ast_address_index().unwrap();
        let cases: Vec<_> = index
            .iter()
            .filter(|n| n.tag == CASEDEF_TAG)
            .map(|n| n.decode_case_def().unwrap())
            .collect();
        assert_eq!(
            cases.iter().map(|c| c.guard.is_some()).collect::<Vec<_>>(),
            [true, true, false]
        );
        for case in cases {
            let RawTree::NatAst { tag, value, .. } = case.pattern else {
                panic!()
            };
            assert_eq!(tag, IDENT_TAG);
            assert_eq!(file.render_name(value).unwrap(), "_");
        }
    }
}
