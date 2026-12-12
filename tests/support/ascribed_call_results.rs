use dotty::core::SourceId;
const SOURCE_ID: SourceId = SourceId::from_index(2553);
const RESULTS: [(&str, &str); 6] = [
    ("Int", "7"),
    ("Boolean", "true"),
    ("Long", "9000000000L"),
    ("Float", "-0.0f"),
    ("Double", "4.9e-324"),
    ("Unit", "()"),
];
fn source(ty: &str, literal: &str, arity: usize, injected: bool, wrappers: usize) -> String {
    let input = if ty == "Unit" { "Int" } else { ty };
    let (signature, args, value, primitive) = match arity {
        0 => (
            String::new(),
            String::new(),
            literal.to_owned(),
            String::new(),
        ),
        1 => (
            format!("a:{input}"),
            "x".into(),
            "a".into(),
            format!("x:{input}"),
        ),
        2 => (
            format!("a:{input},b:{input}"),
            "x,x".into(),
            "b".into(),
            format!("x:{input}"),
        ),
        _ => unreachable!(),
    };
    let value = if ty == "Unit" { "()" } else { &value };
    let (constructor, field, receiver) = if injected {
        (
            "(target:Target)",
            "private val inner:Target=target;",
            "inner",
        )
    } else {
        ("", "", "target")
    };
    let parameters = if injected {
        primitive
    } else if primitive.is_empty() {
        "target:Target".into()
    } else {
        format!("{primitive},target:Target")
    };
    let mut body = format!("{receiver}.accept({args})");
    for _ in 0..wrappers {
        body = format!("(({body}):{ty})");
    }
    format!(
        "package example;class Target {{def accept({signature}): {ty} = {value}}};class Reader{constructor} {{{field}def call({parameters}): {ty} = {body}}}"
    )
}
fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "AscribedCallResults.scala",
        SOURCE_ID,
    )
    .unwrap_or_else(|e| panic!("{e:?}\n{text}"))
}
#[test]
fn ascribed_results_complete_all_existing_sibling_call_arities_and_result_families() {
    for (ty, literal) in RESULTS {
        for arity in 0..=2 {
            for injected in [false, true] {
                emit(&source(ty, literal, arity, injected, 0));
                emit(&source(ty, literal, arity, injected, 2));
            }
        }
    }
}
