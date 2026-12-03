# Long-selector matches in primitive call arguments

Base main: `97242c9a459ad866a6d8c46fb5251dc58f8e50b5`. Reference Scala 3.9.0
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

Standalone JVM/TASTy matches already support Long selectors and literal
alternatives. The primitive sibling-call argument preflight and bytecode audit
currently admit only Int/Boolean selectors. Extend that existing path for Long,
reusing canonical match validation, JVM lowering and TASTy encoding.

## Increments

1. Reproduce the gap with a standalone control and an argument containing exact
   Long patterns, alternatives, optional Boolean guards and a final wildcard.
2. Admit bounded Long selectors and ordered Long literal/alternative cases. Audit
   two-slot selector temporaries, lstore/lload, exact long constants, lcmp and
   ifeq/ifne hit/miss tests before the existing shared guard/body and result join.
3. Cover all five primitive results, receivers, argument positions, nested values,
   exact slots/frames/bounds, malformed plans, budgets, determinism and all 64 bits.
4. Execute actual Rust pairs using independent Java/pinned Scala clients before
   and after isolated from-TASTy rebuilding; document and run the complete gates.

Evaluate the selector once. Alternative hits share one guard/body; a false guard
skips the entire case. Preserve literal bits, original case/alternative order and
source/typed bindings in TASTy. Selector temporaries occupy two local slots and
retain a high-water mark across nested paths; sibling paths may reuse slots.

The final case remains an unguarded plain wildcard. Existing Int and Boolean
argument forms retain their scope. No numeric conversion or Long arithmetic is
added. Float/Double/reference selectors, binders, typed/wildcard alternatives,
guarded final wildcards and general argument blocks/locals/returns/calls remain
excluded. Existing arity, operand, depth, node and output limits remain mandatory;
validation is read-only and publishes no partial artifacts.
