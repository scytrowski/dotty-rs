# Multiple Int cases in primitive call arguments

Base main: `f11056c955c55c5bbfd6721ced2dbaca5c13966e`. Reference Scala 3.9.0
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

The existing JVM lowering and standalone semantic pickler support several Int
literal cases. The primitive sibling-call argument preflight and bytecode audit
currently require two cases, leaving the same expression unavailable in a call.

## Increment plan

1. Reproduce the gap with a standalone control and an argument containing repeated
   literals, multiple optional guards and a final wildcard.
2. Extend the existing pickler preflight and bytecode audit for an ordered sequence
   of Int literals followed by one unguarded plain wildcard. Reuse JVM lowering,
   semantic match validation and TASTy MATCH/CASEDEF encoding.
3. Cover primitive categories, both receivers, argument positions, nested selectors/
   guards/bodies, exact branch targets/joins/frames, malformed plans and limits.
4. Execute actual Rust artifacts with Java and pinned Scala, including isolated
   from-TASTy rebuilding; document results and run the complete CI gates.

Evaluate the selector once. Each reached case tests its exact signed Int pattern;
only a matching pattern evaluates its guard. A false guard continues at the next
case, including a repeated literal. A selected body skips all later cases and
joins the result. Support all five existing primitive result categories and Unit
callee results, within existing arity, operand, depth, node and bytecode limits.

Boolean argument matches retain their two-case contract. Other selector families,
alternatives, binders, typed/parenthesized patterns, wildcard prefixes, guarded
final wildcards and general argument blocks/locals/returns/calls remain excluded.
No new AST or semantic model, production dependency, numeric conversion, switch
optimization or public source-compiler surface is introduced.

Both producers borrow one canonical session and exact typed roots. Validation is
read-only, authenticates source/typed bindings and declaration identity, and
publishes no partial artifacts. Compatibility is semantic/runtime rather than
byte equality with Scala's lowering.
