use dotty::core::SourceId;

const SOURCE_ID:SourceId=SourceId::from_index(2548);
fn emit(text:&str)->dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(text,"ParenthesizedLeaves.scala",SOURCE_ID).unwrap_or_else(|e|panic!("{e:?}\n{text}"))
}
#[test]
fn parenthesized_leaves_work_for_all_primitive_formals_fields_and_literals() {
    for (ty,_,_) in super::if_call_arguments::TYPES {
        emit(&super::if_call_arguments::source(ty,"((x))",false,0));
    }
}
