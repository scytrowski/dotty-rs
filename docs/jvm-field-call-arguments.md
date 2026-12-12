# Primitive field call arguments

The subsequent [parenthesized leaf contract](jvm-parenthesized-leaf-arguments.md)
removes the direct primitive leaf parentheses exclusion recorded by this increment.

The later [Boolean argument contract](jvm-boolean-call-arguments.md) also admits
private Boolean field leaves inside !, &, | and ^ call operands.

Research on main `05e73ffe41` found 56 source programs accepted by the standalone
JVM pipeline and rejected by paired JVM/TASTy validation. They cover literal-initialized
private val/var fields of exact Int, Boolean, Long, Float and Double types, implicit
and explicit current-this reads, and injected-field/reference-formal receivers.
Int reads also occur within the existing five arithmetic argument operators.

The increment admits those field leaves in direct one/two-argument sibling calls,
including either/both binary positions and mixed primitive categories. Existing
receiver, constructor, method-root and exact result/signature restrictions remain.
Field ownership and identity come from the canonical class-state plan. Reuse
ordinary field validation and SELECT projection, then audit aload_0/getfield with
the exact owner, name and descriptor. Category-two values and preceding operands
must contribute to the exact stack peak. No frontend or JVM lowering extension
is required.

Local operands, other-instance/inherited/static fields, public accessors, reference
arguments, conversions, nested calls and new control-flow argument forms remain
outside this increment. Parentheses inside Int arithmetic retain their existing
support; this does not add standalone parenthesized or ascribed leaves.

Implementation increments:

1. Pin the researched gap and focused source regressions.
2. Reuse canonical field validation/projection and extend the bytecode operand audit.
3. Cover identity, encoded-field corruption, stack widths and supported compositions.
4. Execute Java/Scala consumers on actual Rust output and isolated from-TASTy output.
5. Update contracts and run the complete repository, JDK and pinned Scala gates.

Reference: Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0 and Java 21
[getfield instruction contract](https://docs.oracle.com/javase/specs/jvms/se21/html/jvms-6.html#jvms-6.5.getfield).

Validation covers the 56 researched forms, 300 mixed primitive/result/receiver
combinations, and 108 independent bytecode corruptions in operand reads and
constructor initialization. Missing field/this bindings, foreign field owners,
changed qualifiers or spelling and reused typed operands fail without mutating
the semantic store. Shadowed formals, deterministic output and projection limits
have separate regressions.

The three-class runtime fixture and independent Java/Scala clients execute 495
checks each on actual Rust originals and classes reconstructed from isolated
TASTy (1,980 checks total). They cover mutable and immutable state, all five
primitive categories, raw floating bits including NaN and signed zero, argument
order, aliases, independent instances, Int overflow and division/remainder,
Unit results, null receivers and arithmetic exceptions before invocation. All six
original artifact hashes remain unchanged. The source and clients also pass
separately under the pinned Scala source compiler. This establishes executable
semantic interoperability rather than byte identity with scalac. Reuse the
existing strict expression target, 38-target inventory and four shard assignments.

For an injected receiver, companion primitive fields currently require literal
initializers; earlier-field copies and other computed initializers remain outside
that constructor audit. Primitive fields may precede or follow the alias in
source order. Reference-formal receivers retain ordinary class-state initializer
validation. No field accessor or new constructor signature is synthesized.

The full strict expression target passed 181 tests in 485.02 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate
load. Only its measured estimate and derived totals change; the historical
baseline, target inventory and shard assignments remain unchanged.
