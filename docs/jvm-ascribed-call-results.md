# Ascribed primitive sibling-call results

Base main: `15dd1e546d49000aa978ece5f3d3097ee8e6b8df`. Reference Scala 3.9.0 revision
`777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0 and Java 21 (major 65).

## Increments and scope

1. Reproduce paired rejection of `(target.accept(x):Long)` after frontend
   completion, preserving an unwrapped positive control for each call family.
2. Recognize original method-result TYPED chains for signature admission and
   call validation; audit the same canonical primitive call beneath the wrappers.
3. Check malformed source/typed bindings, spans, TypeTrees, cycles, limits and
   encoded code; run frozen Java/Scala clients on original and from-TASTy output.
4. Update public contracts and complete local and hosted validation gates.

Support explicit canonical unqualified Int/Boolean/Long/Float/Double/Unit
ascriptions around the whole result of an existing same-source sibling call
with zero, one or two arguments. Preserve nested wrappers, source parentheses,
both bounded receiver forms, ordered/mixed-width arguments, primitive/Unit
results and existing unused primitive formals on field receivers. Unit here is
the result of a void callee; this adds no primitive-value discard or adaptation.

The frontend already creates the genuine TYPED, TypeTree and Apply nodes, and
JVM lowering already emits these same-category ascriptions transparently. Paired
validation rejected the wrapped shape: mixed caller-signature admission and
primitive call dispatch required the Apply to equal the raw method body, while
the artifact audit also expected Apply at that root. Keep the original root in
both plans. A bounded read-only walk of its actual TYPED result edges identifies
the existing call for both signature admission and body validation. Validate all
source/typed wrappers and TypeTrees using the existing ascription validator.

The encoded-code audit follows only canonical primitive/Unit TYPED chains,
checks every TypeTree and stable result family, and includes wrappers and their
TypeTrees in existing depth/item accounting before auditing the operands.
Methodref/Fieldref ownership, signed callee categories, receiver loads, operand
order, descriptors, return opcodes, stack/local bounds and frames keep their
existing exact checks. Numeric source parentheses also check their SourceId,
matching the other primitive validators. Failure remains read-only and returns
no artifacts.

Projection preserves every genuine TYPED/TypeTree and the original Apply,
arguments and canonical target identities. Wrappers add no JVM instruction,
conversion, local or frame. Compatibility is semantic, not byte identity with
Scala output. No AST model, dependency or JVM lowering change is needed.

Only the existing whole method-result position is extended. A genuine typed
Block, branch, local initializer, return or argument is not traversed to locate a
call. Existing elided numeric source-block aliases remain transparent when they
map to that same call root. New receiver forms, nested calls, reference/Unit
arguments, conversions, qualified/aliased/generic/singleton ascription syntax
and result adaptation remain excluded.

## Evidence

Six integration regressions cover all six results, three arities and both
receivers. There are 390 complete descriptor/Code/bounds/frame comparisons and
deterministic class/TASTy emissions, including existing If/Match/argument
ascriptions, mixed layouts, distinct formals, unused wide formals and elided
numeric aliases. Wire checks inspect 108 one/two/four-TYPED chains terminating
at the original Apply and exact signed callee category/arity.

Thirty-six canonical plans reject 792 missing/wrong source bindings, 432 foreign
source spans, 180 forged typed shapes/types/spans/cycles and 72 projection-limit
cases with unchanged semantic-store checkpoints. The artifact checker rejects
342 individual instruction/operand/stack/local mutations. Two focused contract
unit tests check canonical wrapper counts through the hard depth limit,
same-width family changes, malformed TypeTrees, stale edges and cycles.
The old direct noarg-ascription negative becomes an explicit positive; its other
receiver/position/discard exclusions remain unchanged.

Pinned Scala
[`BCodeBodyBuilder.scala`](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/compiler/src/dotty/tools/backend/jvm/BCodeBodyBuilder.scala#L471)
forwards a Typed expression directly to its operand. Independently compiled
Scala-source versions pass the frozen Java/Scala client expectations separately
(147,280 checks), without treating Scala-generated output as Rust acceptance.

Two runtime producers wrap the results of 30 noarg calls and 104 argument calls
twice. Reuse the frozen noarg/ascribed-argument sources and their existing
clients without copying clients or expanded producers. Actual Rust originals
and classes rebuilt from isolated sidecars pass 294,560 Java/Scala checks, with
all 28 original artifact hashes unchanged. Coverage includes state/counts,
aliasing, argument order, Unit effects, null receivers, selected/skipped
exceptions, wide values, signed zeros, subnormals, infinities and NaN
classification; no NaN payload guarantee is added. The distinct combined
producer receipt is `ascribed_call_results`.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions ascribed_results --locked -- --nocapture --test-threads=1
```

Retain the mandatory expression target, all 38 strict targets, the four shard
assignments and historical timing baseline. Remeasure only the complete serial
expression target and derived estimates. Local tests reuse the preceding sprint's
isolated Cargo cache with opt-level=1/debug=0; timing is validation evidence rather
than a performance comparison.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,327 workspace tests (57 existing ignored), 86 all-feature doctests, the
standalone compiler client (166 passing across 29 targets, 16 existing ignored),
formatting, frontend boundaries, Clippy/rustdoc with warnings denied, workflow/
strict-inventory/timing checks and git diff --check. The mandatory JDK gate runs
1,197 tests across six targets with no ignored tests and required external checks.

The full strict expression target passed 350 tests in 1038.86 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent validation load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 609 tests,
no ignored tests. The three focused follow-ups, the expanded 1,766-test JVM gate
(20 targets, no ignored tests) and the aggregate all pass. All twenty-seven
producer receipts and original artifact hashes match their recorded expectations.
