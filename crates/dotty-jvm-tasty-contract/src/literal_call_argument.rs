//! Exact constant pushes for the bounded primitive sibling-call audit.
use dotty_classfile::constant_pool::{ConstantPool, ConstantPoolEntry, ConstantPoolIndex};
use dotty_core::types::Constant;

use super::{take_factory_call_opcode, take_factory_call_operand};

fn pool_index(
    code: &[u8],
    pc: &mut usize,
    category_two: bool,
) -> Result<ConstantPoolIndex, String> {
    if category_two {
        return take_factory_call_operand(code, pc, 0x14, "ldc2_w");
    }
    match code.get(*pc) {
        Some(0x12) => {
            *pc += 1;
            let index = code.get(*pc).copied().ok_or("truncated ldc index")?;
            *pc += 1;
            Ok(ConstantPoolIndex(u16::from(index)))
        }
        Some(0x13) => {
            let index = take_factory_call_operand(code, pc, 0x13, "ldc_w")?;
            if index.0 <= u16::from(u8::MAX) {
                return Err("noncanonical wide literal index".into());
            }
            Ok(index)
        }
        _ => Err("literal requires ldc or ldc_w".into()),
    }
}

/// Consume the exact push selected by CodeBuilder, including raw floating bits.
pub(super) fn take_literal(
    pool: &ConstantPool,
    code: &[u8],
    pc: &mut usize,
    value: &Constant,
) -> Result<(), String> {
    let small = match value {
        Constant::Int(v @ -1..=5) => Some((i64::from(*v) + 3) as u8),
        Constant::Boolean(v) => Some(0x03 + u8::from(*v)),
        Constant::Long(0) => Some(0x09),
        Constant::Long(1) => Some(0x0a),
        Constant::FloatBits(0) => Some(0x0b),
        Constant::FloatBits(0x3f80_0000) => Some(0x0c),
        Constant::FloatBits(0x4000_0000) => Some(0x0d),
        Constant::DoubleBits(0) => Some(0x0e),
        Constant::DoubleBits(0x3ff0_0000_0000_0000) => Some(0x0f),
        _ => None,
    };
    if let Some(opcode) = small {
        return take_factory_call_opcode(code, pc, opcode, "primitive literal");
    }
    if let Constant::Int(value) = value {
        if let Ok(value) = i8::try_from(*value) {
            take_factory_call_opcode(code, pc, 0x10, "bipush")?;
            if code.get(*pc).copied().map(|b| b as i8) != Some(value) {
                return Err("bipush literal differs from source".into());
            }
            *pc += 1;
            return Ok(());
        }
        if let Ok(value) = i16::try_from(*value) {
            take_factory_call_opcode(code, pc, 0x11, "sipush")?;
            let bytes = code.get(*pc..*pc + 2).ok_or("truncated sipush literal")?;
            if i16::from_be_bytes([bytes[0], bytes[1]]) != value {
                return Err("sipush literal differs from source".into());
            }
            *pc += 2;
            return Ok(());
        }
    }
    let index = pool_index(
        code,
        pc,
        matches!(value, Constant::Long(_) | Constant::DoubleBits(_)),
    )?;
    let matches = match (value, pool.get(index)) {
        (Constant::Int(a), Some(ConstantPoolEntry::Integer(b))) => a == b,
        (Constant::Long(a), Some(ConstantPoolEntry::Long(b))) => a == b,
        (Constant::FloatBits(a), Some(ConstantPoolEntry::Float(b))) => *a == b.to_bits(),
        (Constant::DoubleBits(a), Some(ConstantPoolEntry::Double(b))) => *a == b.to_bits(),
        _ => false,
    };
    if !matches {
        return Err("literal pool tag or value differs from source".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accepts(entry: ConstantPoolEntry, index: u16, code: &[u8], value: Constant) -> bool {
        let mut entries = vec![Some(ConstantPoolEntry::Integer(0)); usize::from(index)];
        entries[usize::from(index) - 1] = Some(entry);
        let pool = ConstantPool::from_entries(entries);
        let mut pc = 0;
        take_literal(&pool, code, &mut pc, &value).is_ok() && pc == code.len()
    }

    #[test]
    fn literal_pool_index_width_and_category_are_independent() {
        assert!(accepts(
            ConstantPoolEntry::Integer(32768),
            255,
            &[0x12, 255],
            Constant::Int(32768)
        ));
        assert!(accepts(
            ConstantPoolEntry::Integer(32768),
            256,
            &[0x13, 1, 0],
            Constant::Int(32768)
        ));
        assert!(!accepts(
            ConstantPoolEntry::Integer(32768),
            255,
            &[0x13, 0, 255],
            Constant::Int(32768)
        ));
        assert!(accepts(
            ConstantPoolEntry::Long(4294967297),
            1,
            &[0x14, 0, 1],
            Constant::Long(4294967297)
        ));
        assert!(!accepts(
            ConstantPoolEntry::Long(4294967297),
            1,
            &[0x12, 1],
            Constant::Long(4294967297)
        ));
        assert!(!accepts(
            ConstantPoolEntry::Long(1),
            1,
            &[0x12, 1],
            Constant::Int(32768)
        ));
        for code in [&[0x12][..], &[0x13, 1][..], &[0x14, 0][..], &[0x12, 0][..]] {
            assert!(!accepts(
                ConstantPoolEntry::Integer(32768),
                1,
                code,
                Constant::Int(32768)
            ));
        }
    }

    #[test]
    fn floating_literal_comparisons_preserve_zero_sign_and_nan_payloads() {
        for bits in [0x8000_0000u32, 1, 0x7f80_0000, 0x7fc0_0001, 0x7fc0_1234] {
            assert!(accepts(
                ConstantPoolEntry::Float(f32::from_bits(bits)),
                1,
                &[0x12, 1],
                Constant::FloatBits(bits)
            ));
            assert!(!accepts(
                ConstantPoolEntry::Float(f32::from_bits(bits ^ 1)),
                1,
                &[0x12, 1],
                Constant::FloatBits(bits)
            ));
        }
        for bits in [
            0x8000_0000_0000_0000u64,
            1,
            0x7ff0_0000_0000_0000,
            0x7ff8_0000_0000_0001,
        ] {
            assert!(accepts(
                ConstantPoolEntry::Double(f64::from_bits(bits)),
                1,
                &[0x14, 0, 1],
                Constant::DoubleBits(bits)
            ));
            assert!(!accepts(
                ConstantPoolEntry::Double(f64::from_bits(bits ^ 1)),
                1,
                &[0x14, 0, 1],
                Constant::DoubleBits(bits)
            ));
        }
    }

    #[test]
    fn immediate_boundaries_reject_changed_values_and_noncanonical_forms() {
        let pool = ConstantPool::from_entries(vec![None]);
        for (value, code) in [
            (-1, vec![0x02]),
            (5, vec![0x08]),
            (-128, vec![0x10, 128]),
            (127, vec![0x10, 127]),
            (-32768, vec![0x11, 128, 0]),
            (32767, vec![0x11, 127, 255]),
        ] {
            let mut pc = 0;
            take_literal(&pool, &code, &mut pc, &Constant::Int(value)).unwrap();
            assert_eq!(pc, code.len());
            assert!(take_literal(&pool, &code, &mut 0, &Constant::Int(value - 1)).is_err());
        }
        assert!(take_literal(&pool, &[0x12, 1], &mut 0, &Constant::Int(5)).is_err());
        assert!(take_literal(&pool, &[0x0b], &mut 0, &Constant::FloatBits(0x8000_0000)).is_err());
        assert!(
            take_literal(
                &pool,
                &[0x0e],
                &mut 0,
                &Constant::DoubleBits(0x8000_0000_0000_0000)
            )
            .is_err()
        );
    }
}
