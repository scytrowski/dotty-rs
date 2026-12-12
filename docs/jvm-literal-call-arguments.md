# Primitive literal arguments in sibling calls

The subsequent [parenthesized leaf contract](jvm-parenthesized-leaf-arguments.md)
removes the direct primitive leaf parentheses exclusion recorded by this increment.

The later [Int argument contract](jvm-int-call-arguments.md) also permits trees of
canonical Int arithmetic over these leaves; the literal-only subset retains its
existing bytes and source-shape restrictions.

Direct same-source sibling calls may take one or two Int, Boolean, Long, Float
or Double operands. This increment adds primitive literal leaves to the existing
direct caller-formal operands. Binary calls may mix literals and formals in either
position. The unique public concrete monomorphic callee retains one plain clause
and an exact primitive or Unit result. No numeric widening or boxing is implied.

Receivers retain the immutable constructor-injected field or single reference
caller formal. A reference caller may have zero through one primitive formal for
a unary call, or zero through two for a binary call, in any position; field
callers retain unused primitive formals. Whole-call parentheses are transparent.
Argument parentheses, ascriptions, computed/local/named/default/contextual operands,
nested calls and new construction or receiver forms remain outside this slice.

Every source/typed literal edge must agree in value and singleton type, including
raw floating bits and the bounded spelling of raw numeric source nodes. Reuse the
existing primitive expression validators and constant projection rather than
creating a second numeric parser. Primitive signed callee signatures use canonical
parameter types, not singleton types. Failure stays read-only and yields no
partial paired batch. Preserve noarg, formal-only unary/binary and setter bytes.

The encoded audit must recognize the producer's iconst/bipush/sipush/ldc/ldc_w,
lconst/ldc2_w and fconst/dconst forms; pool entries must have the exact tag and
value, comparing floating bits including signed zero. Integer immediates must
retain their signed width. Constant-pool width and category are independent:
Long/Double use ldc2_w even with a small index. The existing straight-line receiver,
ordered operands, target, return and exact stack/local checks remain required.
See [JVMS 21 instruction contracts](https://docs.oracle.com/javase/specs/jvms/se21/html/jvms-6.html).

Research on main ffe3a69dc0 found 145 frontend/JVM successes and 145 paired
rejections: 29 literal spellings across injected fields, reference formals and
first/second/both binary literal positions. Values include immediate boundaries,
Int/Long extrema, equal low Long bits, signed zeros and subnormal/maximum floats.
Release evidence must consume actual Rust paired output using JDK 21 and pinned
Scala 3.9.0, including reconstruction from isolated TASTy sidecars.

Validation covers the original 145 boundary cases and another 2,880 generated
input/result/receiver combinations, including both binary mixed positions and
two literals. The 145 encoded callers each reject eight independent corruptions
(1,160 total): wrong values, pool tags/indices, pushes, targets, returns or bounds.
Private constant-audit tests cover index 255/256, truncated inputs, noncanonical
push forms, integer widths, signed floating zero and raw NaN payload differences.
NaN/infinity values are not new source-literal syntax; raw-bit unit tests exercise
the audit, while clients can also pass them through existing primitive formals.
Source/typed value or singleton forgeries, missing bindings and a reused typed
leaf fail read-only. Deterministic output, class renaming/reordering and validation/
projection limits retain their existing contracts.

The runtime fixture has three classes, 174 ordinary methods, and 130 generated
Reader padding methods that force wide constant-pool indices without a checked-in
expanded source fixture. Identical minimum Int arguments use ldc in Holder and
ldc_w in Reader. Java and Scala each execute 7,976 checks against original public
Rust paired output and isolated from-TASTy output (31,904 checks total). They
check ordered stored operands, exactly-once effects, aliases, independent state,
null receivers, literal/formal mixtures, two literal operands and Unit calls.
All six original artifact hashes remain unchanged. The source and clients are
also checked against the pinned Scala-produced reference independently. The
existing expression target carries this gate; no CI target or shard is added.
