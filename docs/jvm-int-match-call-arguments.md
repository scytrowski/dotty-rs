# Int-selector matches in primitive call arguments

Base main: `d9456e558031cbf8e198edfe36c8e84a9821b7fb`. Scala 3.9.0 reference
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

Research found 480 source programs accepted by direct JVM emission and rejected
by paired JVM/TASTy planning. Their 40 standalone match controls pass both
producers. The matrix covers five result categories, signed Int patterns,
arithmetic/mask/ascribed selectors, optional guards, nested matches, both receiver
forms and six argument layouts.

## Contract and increments

1. Reproduce the missing Int-pattern CASEDEF in a call argument.
2. Admit an Int selector, one exact Int literal case with an optional Boolean
   guard, and a final unguarded plain wildcard. Reuse semantic match validation,
   MATCH/CASEDEF encoding and JVM lowering; extend the existing operand audit.
3. Authenticate primitive categories, literal values, guard/wildcard bindings,
   branches, stack/local bounds and frames; test malformed plans, budgets,
   determinism, constant-push widths and signed extrema.
4. Execute actual Rust pairs with independent Java/pinned Scala clients and
   repeat after isolated `-from-tasty` rebuilding with original hashes unchanged.
5. Update public docs and run general/JDK/strict checks and PR CI.

Selectors, guards and bodies compose with existing bounded primitive operands.
Evaluate the selector once and a reached guard once. A failed literal skips the
guard; a mismatch and a false guard reach the same wildcard body. Only the
selected body runs. Results are Int/Boolean/Long/Float/Double; the callee may also
return Unit. Existing call arities, caller formals and receiver restrictions stay
in force. The supported Boolean argument forms retain their previous behavior.

Signed Int patterns retain all 32 bits. The audit uses the exact constant push,
selector store/load, `if_icmpne`, optional guard `ifeq`, result join, stack peak and
temporary-slot high-water mark. The comparison follows the Java 21
[integer branch instruction contract](https://docs.oracle.com/javase/specs/jvms/se21/html/jvms-6.html#jvms-6.5.if_icmp_cond).
No switch optimization or numeric conversion is introduced.

Extra cases, Int exhaustiveness without a wildcard, wildcard prefixes, guarded
final wildcards, binders, alternatives, typed/parenthesized patterns, Long/Float/
Double/reference selectors and general blocks/locals/returns/nested calls in
arguments remain excluded. The existing empty-statements case-body wrapper is
retained only at that boundary.

Both producers borrow one canonical session and exact typed roots. Ordinary match
validation authenticates source/typed bindings, spans, primitive types, raw signed
literal syntax, wildcard identity, coverage and joins. TASTy retains original
patterns, order and guard placement without synthetic declarations or defaults.
Failure is read-only and publishes no partial artifacts. Acceptance means
semantic/runtime compatibility, not byte equality with Scala's lowering.
