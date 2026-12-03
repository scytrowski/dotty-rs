# Int literal alternatives in primitive call arguments

Base main: `07708b1989f519876c9d4260b3c012e15b68b18f`. Reference Scala 3.9.0
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

Standalone matches already support literal alternatives. Primitive sibling-call
arguments reject the identical expression because their pattern preflight and
bytecode audit only admit individual literals. Extend that existing path for Int
literal alternatives; reuse canonical pattern validation, JVM match lowering and
TASTy ALTERNATIVE/MATCH/CASEDEF encoding.

## Increments

1. Reproduce the gap with a standalone control and an argument containing nested
   alternatives, duplicate literals, optional guards and a final wildcard.
2. Admit bounded Int literal alternatives in non-final cases. Authenticate source/
   typed identity and exact literal bits using existing pattern validation; audit
   every hit/miss edge and the shared guard/body before the existing result join.
3. Cover composition, primitive results, receivers, slots, malformed plans, budgets,
   exact control flow, constant widths, frames and deterministic artifacts.
4. Execute actual Rust pairs using independent Java/pinned Scala clients before
   and after isolated from-TASTy rebuilding; document and run the complete gates.

The selector runs once. Alternative literals are tested in source order. Every
hit enters the same guard/body, and a false guard skips the entire case. A selected
body skips later cases and joins the primitive result. Preserve nested alternative
structure and duplicate literals in TASTy. Parentheses inside alternative patterns
use existing canonical pattern handling; no declaration identity is reconstructed.

The final case remains an unguarded plain wildcard. Boolean argument matches retain
their existing two-case literal contract. Other selector families, binders, typed/
wildcard alternatives, guarded final wildcards and general argument blocks/locals/
returns/calls remain excluded. Existing arity, operand, depth, node and output
limits remain mandatory; validation is read-only and publishes no partial artifacts.
