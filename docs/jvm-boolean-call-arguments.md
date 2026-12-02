# Boolean operator call arguments

The later [comparison argument contract](jvm-comparison-call-arguments.md) also
admits Int comparisons and Boolean equality within these operand trees.

Research on main `5f3edec779` found 120 source programs whose standalone JVM
output passes 480 JDK 21 truth-table checks while paired JVM/TASTy validation
rejects every program. The same source programs independently pass 480 checks
when compiled by pinned Scala 3.9.0. Existing literal/formal/field controls pass
48 paired cases. Neither reference compilation nor standalone JVM execution
establishes new paired or from-TASTy acceptance.

This increment admits canonical prefix ! and infix Boolean &, | and ^ trees as
operands of existing direct one/two-argument same-source sibling calls. Leaves
are exact Boolean literals, caller formals or private current-this field reads.
Support nesting, parentheses around computed trees and within them, both argument
positions, injected-field/reference-formal receivers and mixed primitive/result
categories. Preserve existing exact roots, signatures and receiver restrictions.
Standalone parenthesized leaves, local/ascribed/Block/If/Match operands, nested
calls, equality, comparisons, && and || remain unsupported in this call slice.

1. Pin the source regression and scope.
2. Reuse canonical Boolean validation/projection and extend the operand audit.
3. Verify instruction identity, source bindings, exact stack/local bounds,
   limits, determinism and rejection without partial paired output.
4. Execute Java/Scala consumers on actual Rust pairs and independently rebuilt
   isolated TASTy output, with original hashes unchanged.
5. Update public contracts and run all repository, JDK and pinned Scala gates.

Use the existing primitive argument shape preflight before ordinary expression
validation. Boolean binary operators lower as iand/ior/ixor; negation evaluates
its operand, then iconst_1/ixor. A binary relative stack peak is max(left peak,
1 + right peak), while negation needs max(operand peak, 2). Include the receiver
and preceding argument widths in the complete method bound. Identity comes from
canonical operator symbols, never spelling alone. The shared validation and
projection retain source/typed bindings, field/formal identity and work/depth
limits. No new frontend or standalone JVM lowering is required.

Reference: Scala revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0,
class-file major 65 and [JVMS 21 instruction contracts](https://docs.oracle.com/javase/specs/jvms/se21/html/jvms-6.html).

Eight regression tests cover the 120 research forms, 480 mixed primitive/result/
receiver combinations, Int-arithmetic operands beside Boolean operands, 132
independent bytecode corruptions, binding/operator/type identity, reused nodes,
projection limits, source reordering/renaming and deterministic output. Positive
parenthesized operator trees are distinguished from unsupported parenthesized
leaves, ascriptions and control-flow operands.

The three-class fixture has independent Java/Scala consumers with explicit truth
tables. Each executes 1,463 checks on original Rust classes and on separately
rebuilt isolated TASTy output (5,852 checks total). They cover all Boolean pairs,
mutable/immutable fields, both operand positions, category-two neighbors, all
primitive/Unit results, exactly-once calls, stored argument order, formal/field
shadowing, independent state, shared aliases and null receivers. Original hashes
remain unchanged. Source-produced Scala reference checks are separate evidence.
The existing expression target carries the gate, preserving the 38-target
inventory, four assignments and historical baseline.

The full strict expression target passed 189 tests in 472.02 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate
load. Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.
