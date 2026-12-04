# Parenthesized primitive call leaves

Base main: `34c081c2018974554a44648e9e0c39df52a9d8f8`. Reference Scala 3.9.0 revision
`777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0 and Java 21 (major 65).

## Increments and scope

1. Reproduce rejection of `target.accept(((x)))` after genuine frontend completion.
2. Authenticate source-only parentheses before dispatching existing primitive leaves.
3. Verify bindings, source identity, cycles, canonical literal wire bits, unchanged
   descriptors/code/bounds/frames and deterministic artifacts.
4. Execute JDK and pinned Scala original/from-TASTy clients; update contracts,
   measure the complete expression target and run local/hosted repository gates.

Support nested parentheses around existing Int/Boolean/Long/Float/Double literals,
caller formals and implicit/explicit current-this private fields in sibling call
operands. Unary/binary positions, mixed categories, both receiver forms, unused
formals and primitive/Unit results retain their existing restrictions.

The typer already binds a Parens source node and its result to the same genuine
typed root, preserving the child's position/type. The argument validator previously
dispatched primitive leaves using only their immediate source kind, rejecting the
source-only wrapper before the existing leaf checks could run.

Peel wrappers only for typed literals, identifiers and field selections; computed
operands keep their existing paths. Validate every wrapper's authoritative binding
and source identity and charge source depth/items before following the result.
Then validate the original leaf exactly once with its existing paired span,
singleton/raw-number checks or canonical field/formal ownership/type/spelling and
shadowing rules. A malformed source cycle exhausts the expression-depth limit;
missing/wrong bindings and foreign-source spans reject read-only, without artifacts.

Projection retains the existing IDENT/SELECT/literal root and canonical signed
callee category, with no manufactured typed or TASTy wrapper. The existing JVM
lowering and encoded-code audit need no change: instruction order, widths, pool
loads/fields, stack/local bounds, frames and receiver/operand effects remain those
of the unwrapped call. Source wrappers consume validation limits, rather than
additional typed-projection depth. This establishes semantic interoperability,
not byte identity with Scala-generated files.

Reference/Unit leaves, locals, named/default/contextual operands, conversions,
new nested calls and receiver forms remain excluded. Parentheses do not authorize
new computed numeric expressions or weaken existing bounded expression shapes.

## Evidence

Six focused tests cover all five primitive families and 29 boundary literal
spellings. There are 528 complete descriptor/Code/bounds/frame comparisons across
leaf/receiver/layout forms, repeated deterministic class/TASTy emission and five
Unit callees. Wire checks compare exact literal tags and values, including signed
floating zeros and extrema, without inserting blocks or parentheses. Fifteen
formal/field plans authenticate all three wrappers and their genuine leaf:
120 missing/wrong bindings, 15 foreign-source spans and 15 source cycles reject
with unchanged semantic-store checkpoints. Previous direct literal/field
parentheses exclusions are moved to positive coverage; other exclusions remain.

Pinned Scala [`Typer.scala`](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/compiler/src/dotty/tools/dotc/typer/Typer.scala#L3920)
desugars Parens before typed completion. Independent source compilation with that
compiler checks the frozen Java/Scala client expectations separately.

Two derived producers parenthesize all operands of 128 literal/formal calls and
29 field/computed-Int calls twice. Reuse both frozen source fixtures and their four
clients; copy no clients or expanded Scala producer. Retain the 130 generated
padding methods that exercise ldc/ldc_w. Actual Rust originals and classes rebuilt
from isolated sidecars pass 33,884 Java/Scala checks with all twelve original hashes
unchanged. Coverage includes argument order, alias/state/counts, Unit results,
null receivers, arithmetic exceptions, mixed widths, signed zeros and non-finite
formal/field values. NaN checks classify values and add no payload guarantee.
The distinct combined producer receipt is `parenthesized_leaf_arguments`.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions parenthesized_leaves --locked -- --nocapture --test-threads=1
```

Keep the existing mandatory expression target, all 38 strict targets, four shard
assignments and historical timing baseline. Remeasure only the complete serial
expression target and derived estimates. Local tests use the preceding sprint's
isolated Cargo cache with opt-level=1/debug=0; timing is validation evidence rather
than a performance comparison.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,296 workspace tests (57 existing ignored), 84 all-feature doctests,
the standalone compiler client (164 passing across 27 targets, 15 existing
ignored), formatting, frontend boundaries, Clippy/rustdoc with warnings denied,
workflow/strict-inventory/timing checks and git diff --check. The mandatory JDK
gate runs 1,180 tests across six targets with no ignored tests and required
external checks.

The full strict expression target passed 338 tests in 1039.15 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent validation load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 597 tests,
no ignored tests. The three focused follow-ups, the expanded 1,737-test JVM gate
(20 targets, no ignored tests) and the aggregate all pass. All twenty-five
producer receipts and original artifact hashes match their recorded expectations.
