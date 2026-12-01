# Primitive field call arguments

Research on main `05e73ffe41` found 56 source programs accepted by the standalone
JVM pipeline and rejected by paired JVM/TASTy validation. They cover initialized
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

Planned commits:

1. Pin the researched gap and focused source regressions.
2. Reuse canonical field validation/projection and extend the bytecode operand audit.
3. Cover identity, encoded-field corruption, stack widths and supported compositions.
4. Execute Java/Scala consumers on actual Rust output and isolated from-TASTy output.
5. Update contracts and run the complete repository, JDK and pinned Scala gates.

Reference: Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0 and Java 21
[getfield instruction contract](https://docs.oracle.com/javase/specs/jvms/se21/html/jvms-6.html#jvms-6.5.getfield).
