use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{emit_paired_jvm_tasty_batch, emit_paired_jvm_tasty_class};

const SOURCE: &str =
    include_str!("../fixtures/jvm_tasty_field_initializer_reads/FieldInitializerReads.scala");
const SOURCE_ID: SourceId = SourceId::from_index(2492);
const TYPES: [(&str, &str); 5] = [
    ("Int", "1"),
    ("Boolean", "true"),
    ("Long", "1L"),
    ("Float", "-0.0f"),
    ("Double", "4.9e-324"),
];

fn fixture(id: SourceId) -> dotty::jvm_tasty_artifacts::PairedJvmTastyArtifacts {
    emit_paired_jvm_tasty_class(SOURCE, "FieldInitializerReads.scala", id).unwrap()
}

#[test]
fn earlier_field_copies_cover_all_primitive_mutabilities_and_receivers_in_both_paths() {
    for (ty, literal) in TYPES {
        for source_kind in ["val", "var"] {
            for destination_kind in ["val", "var"] {
                for rhs in ["first", "this.first"] {
                    let source = format!(
                        "package example;class FieldInitializerReads {{private {source_kind} first: {ty} = {literal};def between(): {ty} = first;private {destination_kind} second: {ty} = {rhs};private val third: {ty} = this.second;def get(): {ty} = third}}"
                    );
                    emit_paired_jvm_tasty_class(&source, "FieldInitializerReads.scala", SOURCE_ID)
                        .unwrap();
                    let batch = format!("{source};class Control {{def ready(): Int = 0}}");
                    let output = emit_paired_jvm_tasty_batch(
                        &batch,
                        "FieldInitializerReads.scala",
                        SOURCE_ID,
                    )
                    .unwrap();
                    assert_eq!(output.classes().len(), 2);
                }
            }
        }
        let source = format!(
            "package example;class FieldInitializerReads {{private val first: {ty} = {literal};private var second: {ty} = first;private val third: {ty} = this.second}}"
        );
        emit_paired_jvm_tasty_class(&source, "FieldInitializerReads.scala", SOURCE_ID).unwrap();
        emit_paired_jvm_tasty_batch(
            &format!("{source};class Control {{}}"),
            "FieldInitializerReads.scala",
            SOURCE_ID,
        )
        .unwrap();
    }
}

#[test]
fn field_copy_constructor_preserves_exact_fieldrefs_store_order_widths_and_finality() {
    use dotty_classfile::{
        attribute::Attribute,
        class_file::ClassFile,
        constant_pool::{ConstantPoolEntry, ConstantPoolIndex},
        reader::Reader,
    };
    let pair = fixture(SOURCE_ID);
    let class = ClassFile::decode(&mut Reader::new(pair.classfile_bytes())).unwrap();
    assert_eq!(class.version.major, 65);
    assert_eq!(class.fields.len(), 25);
    assert_eq!(class.methods.len(), 36, "no synthesized field accessors");
    let fields = "IBLFD"
        .chars()
        .zip("IZJFD".chars())
        .flat_map(|(suffix, descriptor)| {
            ["seed", "current", "snapshot", "mirror", "final"]
                .map(|stem| (format!("{stem}{suffix}"), descriptor.to_string()))
        })
        .collect::<Vec<_>>();
    for (i, (field, (name, descriptor))) in class.fields.iter().zip(&fields).enumerate() {
        assert_eq!(class.constant_pool.utf8(field.name_index).unwrap(), name);
        assert_eq!(
            class.constant_pool.utf8(field.descriptor_index).unwrap(),
            descriptor
        );
        assert_eq!(
            field.access_flags.0,
            if [0, 2, 4].contains(&(i % 5)) {
                0x0012
            } else {
                0x0002
            }
        );
        assert!(field.attributes.is_empty());
    }
    let constructor = class
        .methods
        .iter()
        .find(|m| class.constant_pool.utf8(m.name_index) == Ok("<init>"))
        .unwrap();
    assert_eq!(
        class.constant_pool.utf8(constructor.descriptor_index),
        Ok("(I)V")
    );
    let [Attribute::Code(code)] = constructor.attributes.as_slice() else {
        panic!()
    };
    assert_eq!((code.max_stack, code.max_locals), (3, 2));
    assert_eq!(&code.code[..2], &[0x2a, 0xb7]);
    let field_ref = |pc: usize, op: u8, field: &(String, String)| {
        assert_eq!(code.code[pc], op);
        let reference =
            ConstantPoolIndex(u16::from_be_bytes([code.code[pc + 1], code.code[pc + 2]]));
        let Some(ConstantPoolEntry::Fieldref {
            class_index,
            name_and_type_index,
        }) = class.constant_pool.get(reference)
        else {
            panic!()
        };
        assert_eq!(
            class.constant_pool.class_name(*class_index),
            Ok("example/FieldInitializerReads")
        );
        let Some(ConstantPoolEntry::NameAndType {
            name_index,
            descriptor_index,
        }) = class.constant_pool.get(*name_and_type_index)
        else {
            panic!()
        };
        assert_eq!(class.constant_pool.utf8(*name_index).unwrap(), field.0);
        assert_eq!(
            class.constant_pool.utf8(*descriptor_index).unwrap(),
            field.1
        );
    };
    let mut pc = 4;
    for group in 0..5 {
        assert_eq!(code.code[pc], 0x2a);
        let (load, length) = [(0x1b, 1), (0x04, 1), (0x14, 3), (0x12, 2), (0x14, 3)][group];
        assert_eq!(code.code[pc + 1], load);
        pc += 1 + length;
        field_ref(pc, 0xb5, &fields[group * 5]);
        pc += 3;
        for (destination, source) in [(1, 0), (2, 1), (3, 1), (4, 2)] {
            assert_eq!(&code.code[pc..pc + 2], &[0x2a, 0x2a]);
            field_ref(pc + 2, 0xb4, &fields[group * 5 + source]);
            field_ref(pc + 5, 0xb5, &fields[group * 5 + destination]);
            pc += 8;
        }
    }
    assert_eq!(&code.code[pc..], &[0xb1]);
}

#[test]
fn field_copy_tasty_uses_class_owned_valdefs_and_name_bearing_current_this_selects() {
    use dotty_tasty::tasty::{
        DefinitionBody, DefinitionTail, LOCAL_TAG, MUTABLE_TAG, PRIVATE_TAG, QUALTHIS_TAG, RawTree,
        SELECT_TAG, THIS_TAG, TastyFile,
    };
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_class_plan(SOURCE, "FieldInitializerReads.scala", SOURCE_ID, |paired| {
        let output = paired.tasty_plan.pickle().unwrap();
        let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
        let index = file.ast_address_index().unwrap();
        let plan = paired.tasty_plan.plan();
        let mut count = 0;
        for member in plan.members {
            let dotty_tasty_pickler::ClassMemberPicklePlan::Field(field) = member else {continue};
            let declaration = output.declarations().iter().find(|d| d.symbol == field.symbol).unwrap();
            assert_eq!(declaration.owner, plan.class);
            let DefinitionBody::ValDef {rhs, tail, ..} = index.get(declaration.address).unwrap().decode_definition_body().unwrap() else {panic!()};
            let flags = tail.iter().map(|t| match t {DefinitionTail::Modifier(tag) => *tag, _ => panic!()}).collect::<Vec<_>>();
            assert_eq!(flags, if [1, 3].contains(&(count % 5)) {vec![PRIVATE_TAG, LOCAL_TAG, MUTABLE_TAG]} else {vec![PRIVATE_TAG, LOCAL_TAG]});
            if count % 5 != 0 {
                let RawTree::NatAst {tag, value, child, ..} = rhs.unwrap() else {panic!()};
                assert_eq!(tag, SELECT_TAG);
                let stem = ["", "seed", "current", "current", "snapshot"][count % 5];
                let suffix = ["I", "B", "L", "F", "D"][count / 5];
                assert_eq!(file.render_name(value).unwrap(), format!("{stem}{suffix}"));
                assert!(matches!(*child, RawTree::Ast {tag, ..} if tag == if count % 5 == 2 {THIS_TAG} else {QUALTHIS_TAG}));
            }
            count += 1;
        }
        assert_eq!(count, 25);
    }).unwrap();
}
