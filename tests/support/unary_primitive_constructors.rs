use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_class;

const SOURCE_ID: SourceId = SourceId::from_index(2495);

#[test]
fn unary_primitive_constructor_parameters_initialize_private_fields() {
    for ty in ["Boolean", "Long", "Float", "Double"] {
        for kind in ["val", "var"] {
            let source = format!(
                "package example;class Input(seed: {ty}) {{private {kind} current: {ty} = seed;def get(): {ty} = current}}"
            );
            emit_paired_jvm_tasty_class(&source, "Input.scala", SOURCE_ID).unwrap();
        }
    }
}

const SOURCE: &str =
    include_str!("../fixtures/jvm_tasty_unary_primitive_constructors/PrimitiveConstructors.scala");

fn fixture() -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        SOURCE,
        "PrimitiveConstructors.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn unary_primitive_factories_emit_all_complete_paired_classes() {
    let output = fixture();
    assert_eq!(
        output
            .classes()
            .iter()
            .map(|c| c.classfile_path())
            .collect::<Vec<_>>(),
        [
            "example/BoxI.class",
            "example/BoxB.class",
            "example/BoxL.class",
            "example/BoxF.class",
            "example/BoxD.class",
            "example/Factory.class"
        ]
    );
}

#[test]
fn unary_primitive_constructor_and_factory_bytecode_preserves_exact_abi() {
    use dotty_classfile::{
        attribute::Attribute,
        class_file::ClassFile,
        constant_pool::{ConstantPoolEntry, ConstantPoolIndex},
        reader::Reader,
    };
    let output = fixture();
    let factory =
        ClassFile::decode(&mut Reader::new(output.classes()[5].classfile_bytes())).unwrap();
    for (i, (suffix, descriptor, load, wide)) in [
        ("I", "I", 0x1b, false),
        ("B", "Z", 0x1b, false),
        ("L", "J", 0x1f, true),
        ("F", "F", 0x23, false),
        ("D", "D", 0x27, true),
    ]
    .into_iter()
    .enumerate()
    {
        let class =
            ClassFile::decode(&mut Reader::new(output.classes()[i].classfile_bytes())).unwrap();
        let owner = format!("example/Box{suffix}");
        assert_eq!(class.version.major, 65);
        assert_eq!(class.fields.len(), 4);
        assert_eq!(class.methods.len(), 8, "no synthesized accessors");
        for (i, (field, name)) in class
            .fields
            .iter()
            .zip(["initial", "current", "snapshot", "mirror"])
            .enumerate()
        {
            assert_eq!(class.constant_pool.utf8(field.name_index), Ok(name));
            assert_eq!(
                class.constant_pool.utf8(field.descriptor_index),
                Ok(descriptor)
            );
            assert_eq!(
                field.access_flags.0,
                if i % 2 == 0 { 0x0012 } else { 0x0002 }
            );
            assert!(field.attributes.is_empty());
        }
        let constructor = class
            .methods
            .iter()
            .find(|m| class.constant_pool.utf8(m.name_index) == Ok("<init>"))
            .unwrap();
        assert_eq!(
            class
                .constant_pool
                .utf8(constructor.descriptor_index)
                .unwrap(),
            format!("({descriptor})V")
        );
        let [Attribute::Code(code)] = constructor.attributes.as_slice() else {
            panic!()
        };
        assert_eq!(
            (code.max_stack, code.max_locals),
            if wide { (3, 3) } else { (2, 2) }
        );
        assert_eq!(code.code.len(), 28);
        assert_eq!(&code.code[..2], &[0x2a, 0xb7]);
        let field_ref = |pc: usize, op: u8, name: &str| {
            assert_eq!(code.code[pc], op);
            let index =
                ConstantPoolIndex(u16::from_be_bytes([code.code[pc + 1], code.code[pc + 2]]));
            let Some(ConstantPoolEntry::Fieldref {
                class_index,
                name_and_type_index,
            }) = class.constant_pool.get(index)
            else {
                panic!()
            };
            assert_eq!(class.constant_pool.class_name(*class_index).unwrap(), owner);
            assert_eq!(
                class.constant_pool.name_and_type(*name_and_type_index),
                Ok((name, descriptor))
            );
        };
        for (pc, name) in [(4, "initial"), (9, "current"), (22, "mirror")] {
            assert_eq!(&code.code[pc..pc + 2], &[0x2a, load]);
            field_ref(pc + 2, 0xb5, name);
        }
        assert_eq!(&code.code[14..16], &[0x2a, 0x2a]);
        field_ref(16, 0xb4, "current");
        field_ref(19, 0xb5, "snapshot");
        assert_eq!(code.code[27], 0xb1);
        let method_name = format!("make{suffix}");
        let make = factory
            .methods
            .iter()
            .find(|m| factory.constant_pool.utf8(m.name_index).unwrap() == method_name)
            .unwrap();
        assert_eq!(
            factory.constant_pool.utf8(make.descriptor_index).unwrap(),
            format!("({descriptor})L{owner};")
        );
        let [Attribute::Code(code)] = make.attributes.as_slice() else {
            panic!()
        };
        assert_eq!(
            (code.max_stack, code.max_locals),
            if wide { (4, 3) } else { (3, 2) }
        );
        assert_eq!(code.code.len(), 9);
        assert_eq!(
            (
                code.code[0],
                code.code[3],
                code.code[4],
                code.code[5],
                code.code[8]
            ),
            (0xbb, 0x59, load, 0xb7, 0xb0)
        );
        let index = |pc: usize| {
            ConstantPoolIndex(u16::from_be_bytes([code.code[pc + 1], code.code[pc + 2]]))
        };
        assert_eq!(factory.constant_pool.class_name(index(0)).unwrap(), owner);
        let Some(ConstantPoolEntry::Methodref {
            class_index,
            name_and_type_index,
        }) = factory.constant_pool.get(index(5))
        else {
            panic!()
        };
        assert_eq!(
            factory.constant_pool.class_name(*class_index).unwrap(),
            owner
        );
        assert_eq!(
            factory
                .constant_pool
                .name_and_type(*name_and_type_index)
                .unwrap(),
            ("<init>", format!("({descriptor})V").as_str())
        );
    }
}

#[test]
fn unary_primitive_factory_tasty_retains_exact_signed_constructor_parameter_types() {
    use dotty_tasty::tasty::{RenderedParamSig, RenderedSignedName, SELECTIN_TAG, TastyFile};
    let output = fixture();
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[5].tasty_bytes()).unwrap();
    let index = file.ast_address_index().unwrap();
    let mut found = vec![];
    for node in index.iter().filter(|node| node.tag == SELECTIN_TAG) {
        let selected = node.decode_select_in().unwrap();
        let Some(RenderedSignedName::Signed {
            original,
            signature,
        }) = file.render_signed_name(selected.name).unwrap()
        else {
            panic!()
        };
        if original == "<init>" && !signature.parameters.is_empty() {
            found.push(signature);
        }
    }
    assert_eq!(found.len(), 5);
    for (signature, (suffix, ty)) in found.iter().zip([
        ("I", "Int"),
        ("B", "Boolean"),
        ("L", "Long"),
        ("F", "Float"),
        ("D", "Double"),
    ]) {
        assert_eq!(signature.result, format!("example.Box{suffix}"));
        assert_eq!(
            signature.parameters,
            [RenderedParamSig::TermParameter(format!("scala.{ty}"))]
        );
    }
}
