# Int arithmetic call arguments

Research on main 5a47c1407c found 60 source programs accepted by the standalone
JVM pipeline and rejected by paired JVM/TASTy validation. They cover the five
canonical Int arithmetic operators (+, -, *, /, %), nested expressions, injected
field and reference-formal receivers, and either/both binary argument positions.

This increment will admit trees of those operations over Int literals and direct
caller primitive formals. Parentheses inside those Int argument trees are
transparent. Existing one/two-argument call, receiver, canonical target and result
restrictions remain. Numeric widening, other primitive arithmetic, local/field
operands, ascriptions, named/default/contextual arguments, comparisons, control
flow and calls inside arguments remain outside this slice.

Planned increments: contract regression; source/typed validation and TASTy
projection; exact bytecode and operand-stack audit; JDK/pinned Scala consumers;
documentation and complete validation. Reuse existing canonical Int operator
validation/projection and literal-push audit rather than adding a second compiler
expression representation. Preserve existing formal/literal artifacts.

Reference: Scala 3.9.0 revision
777528f19a58e794c9954a42f433373472ec57f8 and
[JVMS 21 instruction contracts](https://docs.oracle.com/javase/specs/jvms/se21/html/jvms-6.html).
Runtime checks must include overflow, truncation toward zero, signed remainder,
minimum Int divided by -1, division by zero before invocation, null receivers,
and exact argument order. Use actual Rust paired output and isolated TASTy
reconstruction; Scala-produced reference fixtures alone are insufficient.
