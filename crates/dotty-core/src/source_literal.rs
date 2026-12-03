//! Owned payloads of supported source literal singleton types.
use crate::{Constant, SemanticStore};

/// The exact value of a supported source literal singleton type.
///
/// This is an owned projection of the session's [`Constant`], rather than a
/// second semantic constant pool. Strings are copied from the original name
/// table; characters remain UTF-16 code units and floating values retain their
/// bits, including signed zero and NaN payloads. Equality compares those bits.
/// Formatting, widening and type relations remain caller or typer concerns.
///
/// The subset matches source literal type projection: Boolean, Char, Int, Long,
/// Float, Double and UTF-8-representable String. Unit and Null are ordinary named
/// source types. Byte/Short, class and UTF-16-only string constants have no view
/// here; this does not extend source syntax or binary constant support.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceLiteral {
    /// A Boolean singleton, preserving `true` versus `false`.
    Boolean(bool),
    /// One UTF-16 code unit, which may be an unpaired surrogate.
    Char(u16),
    /// A signed 32-bit integer singleton.
    Int(i32),
    /// A signed 64-bit integer singleton, distinct from an Int with the same value.
    Long(i64),
    /// An IEEE-754 single-precision singleton, preserved as raw bits.
    FloatBits(u32),
    /// An IEEE-754 double-precision singleton, preserved as raw bits.
    DoubleBits(u64),
    /// Owned decoded text, without quotes or source escape spelling.
    String(Box<str>),
}

impl SourceLiteral {
    /// Copies a supported constant payload from this semantic session.
    /// Interned String names must belong to `store`; unavailable names and
    /// unsupported constant kinds return `None`. Same-slot foreign name IDs
    /// cannot be authenticated. This read-only operation neither allocates a
    /// semantic type nor performs resolution, widening or type inference.
    pub fn capture(store: &SemanticStore, constant: &Constant) -> Option<Self> {
        Some(match constant {
            Constant::Boolean(value) => Self::Boolean(*value),
            Constant::Char(value) => Self::Char(*value),
            Constant::Int(value) => Self::Int(*value),
            Constant::Long(value) => Self::Long(*value),
            Constant::FloatBits(bits) => Self::FloatBits(*bits),
            Constant::DoubleBits(bits) => Self::DoubleBits(*bits),
            Constant::String(name) => Self::String(store.names.try_resolve(*name)?.into()),
            _ => return None,
        })
    }
}
