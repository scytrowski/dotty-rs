# Elided numeric source block wrappers

Base main: `0db72e75ef16f67ae267505c25f7aa50ccbdd377`. Reference Scala 3.9.0 revision
`777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0 and Java 21 (major 65).

## Increments and scope

1. Reproduce paired rejection of `target.accept(({{x}}:Long))` after genuine
   frontend completion; the corresponding single block already works.
2. Authenticate elided numeric source blocks in existing value validators and
   bounded primitive argument preflight without visiting typed roots twice.
3. Check bindings, source identity, malformed cycles, genuine blocks, exact wire
   literal bits, unchanged code/bounds/frames and deterministic artifacts.
4. Execute JDK and pinned Scala original/from-TASTy clients, update public
   contracts and run the complete local and hosted validation gates.

Support empty source blocks around existing Int/Long/Float/Double literals,
caller formals and implicit/explicit current-this private fields, including
primitive ascriptions and existing sibling-call argument compositions. Boolean
leaves retain their previous support and are covered as regression cases.

The typer already maps an expected-value empty source block and its result to
the same canonical typed root. At an expression root, it can retain one genuine
typed BLOCK while eliding the inner empty wrappers. Parentheses inside an
ascription can instead elide all blocks. The numeric value validators previously
required matching source/typed shapes, so extra source-only blocks failed paired
planning even though the canonical typed expression was valid JVM input.

Authenticate each wrapper's authoritative binding, source identity and distinct
result edge, then charge source depth/items before following the result. If the
typed root is itself a BLOCK, recognize an alias only when the source result is
bound to that exact typed root. Preserve genuine BLOCK/result edges and validate
the final canonical expression once using its existing span/type/symbol checks.
Missing/wrong bindings, foreign-source spans and nonempty aliases reject read-only.
Self-edges retain their unsupported-expression rejection; longer source cycles
exhaust the bounded expression-depth budget. Failure produces no artifacts.

Projection retains genuine typed BLOCKs and original literal/IDENT/SELECT roots;
source aliases manufacture no additional typed or wire node. They consume source
validation limits, not typed projection depth. Existing JVM lowering and the
encoded-code audit require no changes: code, descriptors, pool loads, stack/local
bounds, frames, receiver evaluation and argument effects remain those of the
corresponding unwrapped expression. Interoperability is semantic, not byte identity
with Scala-generated artifacts.

This does not admit statements, declarations, assignments, returns, new nested
calls, conversions or reference/Unit operands in bounded call arguments. Existing
computed-expression shapes and paired-span requirements remain unchanged; this
increment does not promise arbitrary control-flow roots inside multiple blocks.
Existing ordinary statement-block support is unaffected.

## Evidence

Six regressions cover all five primitive families and 29 boundary literal
spellings. There are 1,056 complete descriptor/Code/bounds/frame comparisons across
leaf/receiver/layout forms, repeated deterministic class/TASTy emission and five
Unit callees. Wire checks compare exact literal tags and values, including signed
floating zeros and extrema, with one retained BLOCK or no block as prescribed by
the actual typed root. Ten formal/field plans authenticate three source aliases
and their canonical leaf: 80 missing/wrong bindings and 40 span/cycle/nonempty
mutations reject with unchanged semantic-store checkpoints.

Pinned Scala
[`BCodeBodyBuilder.scala`](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/compiler/src/dotty/tools/backend/jvm/BCodeBodyBuilder.scala#L460)
forwards empty value blocks directly to their result. Independently compiled
Scala-source output passes the frozen Java and Scala client expectations
(73,212 checks each), separately from the Rust-produced artifact evidence.

The runtime producer derives 324 leaf-ascription wrappers across 104 calls from
the frozen ascribed-argument fixture: 73 Int, 151 Boolean, 37 Long, 26 Float and
37 Double occurrences. It reuses that source and the existing conditional-call
Java/Scala clients, copying no clients or expanded Scala producer. Its conditions,
branches, arithmetic, shadowing, field state, mixed-width neighbors, primitive/
Unit results, selected/skipped exceptions and null precedence remain independently
observable. Actual Rust originals and classes rebuilt from isolated sidecars pass
292,848 Java/Scala checks with all six original hashes unchanged. NaN checks
classify values without promising payload preservation. The distinct producer
receipt is `numeric_block_wrappers`.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions numeric_blocks --locked -- --nocapture --test-threads=1
```

Keep the existing mandatory expression target, all 38 strict targets, four shard
assignments and historical timing baseline. Remeasure only the complete serial
expression target and derived estimates. Local tests reuse the preceding sprint's
isolated Cargo cache with opt-level=1/debug=0; timing is validation evidence rather
than a performance comparison.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,302 workspace tests (57 existing ignored), 84 all-feature doctests,
the standalone compiler client (164 passing across 27 targets, 15 existing
ignored), formatting, frontend boundaries, Clippy/rustdoc with warnings denied,
workflow/strict-inventory/timing checks and git diff --check. The mandatory JDK
gate runs 1,180 tests across six targets with no ignored tests and required
external checks.

The full strict expression target passed 344 tests in 818.87 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent validation load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 603 tests,
no ignored tests. The three focused follow-ups, the expanded 1,743-test JVM gate
(20 targets, no ignored tests) and the aggregate all pass. All twenty-six producer
receipts and original artifact hashes match their recorded expectations.
