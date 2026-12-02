# Exhaustive Boolean matches in primitive call arguments

Base main: `64b585056a`. Reference Scala 3.9.0 revision
`777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

Research found 300 source programs accepted by direct JVM emission and rejected
by paired JVM/TASTy validation. Their 25 standalone match controls pass both paths.
The experiment varies five result categories, both case orders, ascriptions,
nested bodies/selectors, both receiver forms and six argument layouts.

## Contract and increments

1. Reproduce the missing MATCH operand under a sibling-call APPLY.
2. Admit exactly two unguarded Boolean literal cases, covering true and false
   in either order. Reuse semantic match validation, TASTy projection and JVM
   lowering. Audit the selector's temporary slot, branch destinations, result
   stack peak and exact method local bound.
3. Cover composition, case identity/order, malformed bindings/types, limits,
   determinism and independently corrupted bytecode and stack-map frames.
4. Execute actual Rust artifacts with independent Java and pinned Scala clients,
   and repeat after isolated Scala `-from-tasty` reconstruction.
5. Update supported-subset documentation and run repository/JDK/strict CI gates.

Selectors and bodies compose with existing bounded primitive arguments, including
nested matches. Results are Int, Boolean, Long, Float or Double. Match selectors
run once; only the selected body runs. Temporary slots are released after a match,
reused by sequential arguments and distinct while enclosing match bodies run.
TASTy retains original ordered MATCH/CASEDEF/literal nodes, without a synthetic
wildcard. Existing one/two-argument, receiver, caller-formal and result restrictions
remain in force, including Unit call results with primitive operands.

Guards, binders, alternatives, wildcard/default cases, non-Boolean selectors,
partial or repeated coverage, source locals/blocks, returns and nested calls in
arguments remain excluded. This increment does not expand general match support.
Canonical session identity, source/typed bindings and source spans remain mandatory;
validation is read-only and failure publishes no artifacts.

The reference semantics and compiler are pinned to the repository's
[Scala pattern-matching specification](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/docs/_spec/08-pattern-matching.md).
Acceptance is semantic/runtime interoperability, not byte-for-byte equivalence
with Scala's different lowering of exhaustive matches.
