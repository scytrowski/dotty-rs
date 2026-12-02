# Int arithmetic call arguments

The later [field argument contract](jvm-field-call-arguments.md) also admits
private current-this Int field leaves and direct primitive field operands.

Research on main 5a47c1407c found 60 source programs accepted by the standalone
JVM pipeline and rejected by paired JVM/TASTy validation. They cover the five
canonical Int arithmetic operators (+, -, *, /, %), nested expressions, injected
field and reference-formal receivers, and either/both binary argument positions.

Direct sibling calls admit trees of those infix operations over Int literals and direct
caller Int formals. Parentheses inside those arithmetic argument trees are
transparent; standalone parenthesized leaves keep their existing restriction.
Existing one/two-argument call, receiver, canonical target and result
restrictions remain. Numeric widening, other primitive arithmetic, local/field
operands, ascriptions, named/default/contextual arguments, comparisons, control
flow and calls inside arguments remain outside this slice.

Source validation restricts the complete operand tree before reusing existing
canonical Int operator, formal/literal, binding, span and signature checks.
TASTy projection uses the existing signed SELECTin and APPLY representation;
callee signatures retain canonical Int rather than a constant singleton type.
No expression evaluator or parallel semantic representation is introduced.

The bytecode audit streams the validated typed tree in receiver/left/right order,
checks exact iadd/isub/imul/idiv/irem opcodes and reuses literal/local-load checks.
For a binary arithmetic expression its relative stack peak is max(left peak,
1 + right peak). Each call argument adds the receiver and previously evaluated
argument widths; this matters for preceding Long/Double operands. Exact local
bounds, target references, return opcode and absence of exception handlers retain
their checks. The audit enforces the existing JVM depth/node budgets. Validation
and artifact rejection remain read-only, with no partial paired output.

Regression coverage includes the 60 research forms and 30 constant-only trees,
600 mixed primitive/result/receiver combinations, and 60 independent bytecode or
stack/local/target corruptions. Source binding omissions, changed operator names
or identities, wrong result types, foreign formals and reused typed leaves fail
with typed errors. Deterministic output, class renaming/reordering and projection
depth limits are covered. Existing formal/literal artifact fixtures are retained.

The runtime fixture has three classes and 53 ordinary methods, plus constructors.
Java and Scala each run 2,128 checks against actual Rust public paired output and
classes reconstructed from isolated TASTy (8,512 checks total). They cover all
five operators, nested/two-formal operands, primitive and Unit results, preceding
and following category-2 values, loads beyond compact local slots, effects,
aliases, independent state, null receivers and arithmetic exceptions before
invocation. Source/clients are also checked separately using pinned Scala source
compilation. All six Rust artifact hashes are recorded and remain unchanged by
the consumers. This is executable semantic interoperability, not byte identity
with scalac. The existing expression target carries the gate, preserving the
38-target inventory and four shard assignments.

Reference: Scala 3.9.0 revision
777528f19a58e794c9954a42f433373472ec57f8 and
[JVMS 21 instruction contracts](https://docs.oracle.com/javase/specs/jvms/se21/html/jvms-6.html).
Runtime checks include overflow, truncation toward zero, signed remainder,
minimum Int divided by -1, division by zero before invocation, null receivers,
and exact argument order. The actual Rust paired output is reconstructed from
isolated TASTy;
Scala-produced reference fixtures alone do not establish this guarantee.

Int bitwise conjunction now composes with the argument subset through
[the mask argument extension](jvm-int-mask-call-arguments.md).
