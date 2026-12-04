# Empty-statements primitive block arguments

Base main: `3ee92481bc44a4f262921e2dddcf68b499a6765c`. Reference Scala 3.9.0
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

## Increments and scope

1. Reproduce the standalone/call-argument gap for `{ if (flag) x else seed }`.
2. Admit empty source/typed blocks through argument preflight, preserve the
   callee category in TASTy projection, and audit their child code unchanged.
3. Authenticate genuine BLOCK/result edges, types, code/bounds/frames, projection
   depth, cycles and read-only rejection of statements or malformed plans.
4. Execute JDK and pinned Scala original/from-TASTy clients; document and run the
   complete repository and interoperability gates.

```scala
target.accept({ if (flag) x else seed })
```

Support genuine empty-statements source/typed block values for the existing Int,
Boolean, Long, Float and Double call arguments, including nested wrappers and
supported If, Match, ascription and operator composition. Each block retains its
original typed root, result edge, source binding/span and exact result type.
TASTy preserves BLOCK with no statements and the original result, rather than
inventing a local declaration or flattening the typed tree.

Use the existing JVM block lowering: evaluate the child once, in its existing
receiver/argument order, preserving exceptions and callee state/counts. The block
adds no instruction, temporary, conversion or frame. Its child keeps its actual
stack peak, selector temporary width/high-water mark, joins, frames and slot reuse.
Primitive/Unit callee results and existing receiver/layout restrictions remain.

Charge each genuine wrapper in semantic/audit node and depth limits and in TASTy
projection depth. Projection previously passed the same depth through an empty
block result; nested wrappers now consume it before following their child.
Nonempty-block projection retains its existing handling. Malformed IDs, cycles,
wrong result types and exhausted limits reject read-only, without partial output.

Statements (including discarded pure expressions), declarations, assignments,
local returns, reference/Unit operands, conversions and new nested calls remain
excluded. Bounded argument and match restrictions remain unchanged. Source-only
blocks elided by Boolean-condition completion were excluded by this increment;
[the subsequent Boolean wrapper increment](jvm-boolean-block-wrappers.md) handles
them without manufacturing typed nodes. This increment authenticates genuine
source/typed BLOCK pairs. Direct parenthesized leaf operands were outside this
increment; see the subsequent [leaf parentheses contract](jvm-parenthesized-leaf-arguments.md).

## Focused and compatibility evidence

Seven expression tests cover original nested BLOCK nodes and literal bits across
all five families; 660 result/receiver/layout and nested-composition forms with
complete method descriptors, code, bounds and frame equality against supported
unwrapped controls; five Unit callees; and deterministic output. Shared independent
expectations cover 50 nested-match layouts and 785 byte/bound corruptions rejected
read-only. Thirty missing/wrong wrapper/result bindings, fifteen malformed typed
plans, ten malformed source plans, projection budgets and excluded source forms
have focused rejection coverage with unchanged semantic-store checkpoints.

The contract unit checks all five families' one/two-slot peaks over two operands,
unchanged temporary slots, statement/type/cycle/stale-child rejection before code
consumption, and read-only semantic storage. All 16 contract unit tests pass.

Pinned Scala `BCodeBodyBuilder.scala:460` forwards an empty block to its result in
`genLoadTo`. The repository's JVM lowering and generic BLOCK encoder already
support this shape. Independent pinned Scala source compilation separately
confirms all eight frozen Java/Scala client expectations.

The producer wraps all 52 operands in 26 calls of the existing single-wildcard
fixture twice, deriving its source from the frozen guarded-typed producer. Reuse
all eight clients unchanged. Actual Rust class/TASTy pairs and classes rebuilt
from isolated sidecars pass 35,504 Java/Scala runtime checks with `-Xverify:all`,
original artifact hashes unchanged. The distinct receipt is `empty_block_arguments`.
Coverage includes both receiver forms, both argument positions, primitive/Unit
callees, state/counts, nested guards/matches, a dividing unused selector before
null invocation, extrema, signed zeros and non-finite selector/results. NaN checks
classify values; this adds no payload guarantee or byte equality with Scala.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions empty_block_call_arguments --locked -- --nocapture --test-threads=1
```

Keep the existing expression target mandatory in the Java 21 job and strict
shard 3. Preserve all 38 strict targets, four assignments, historical baseline
and unrelated estimates; remeasure only the complete serial expression target
and derived totals.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,262 workspace tests (57 existing ignored), 80 all-feature doctests, the
standalone compiler client (160 passing across 23 targets, 13 existing ignored),
formatting, frontend boundaries, Clippy/rustdoc with warnings denied, workflow/
strict-inventory/timing checks and git diff --check. The mandatory JDK gate runs
1,170 tests across six targets with no ignored tests and required external checks.

The full strict expression target passed 325 tests in 1067.37 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent validation load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 584 tests,
no ignored tests. The three focused follow-ups, the expanded 1,714-test JVM gate
(20 targets, no ignored tests) and the aggregate all pass. All twenty-three
producer receipts and original artifact hashes match their recorded expectations.
