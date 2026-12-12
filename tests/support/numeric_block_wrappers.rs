use dotty::core::SourceId;
const SOURCE_ID:SourceId=SourceId::from_index(2551);
fn emit(text:&str)->dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
 dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(text,"NumericBlockWrappers.scala",SOURCE_ID).unwrap_or_else(|e|panic!("{e:?}\n{text}"))
}
#[test]
fn numeric_blocks_complete_nested_numeric_ascriptions() {
 for (ty,_,_) in super::if_call_arguments::TYPES {
  emit(&super::if_call_arguments::source(ty,&format!("({{{{x}}}}:{ty})"),false,0));
 }
}
