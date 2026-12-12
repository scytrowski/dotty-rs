# Empty Boolean source block wrappers

Base main: `0a74f2de7750e52485d80a2b518dbdd20bc59637`. Reference Scala 3.9.0,
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

## Increments and scope

1. Reproduce the paired-producer rejection of an empty Boolean condition block.
2. Authenticate elided source wrappers before validating their canonical root.
3. Cover composition, genuine retained blocks, bindings, malformed plans and limits.
4. Execute JDK/pinned Scala clients using original pairs and isolated sidecars;
   update contracts and run the complete repository/interoperability gates.

```scala
target.accept(if ({{flag && other}}) x else seed)
x match { case _:Int if {{flag}} => value; case _ => seed }
```

Expected-Boolean completion already maps empty source blocks and their results
to the same canonical typed root. Expression-root completion may retain a genuine
typed BLOCK, for example the outer match-guard block while removing inner empty
wrappers. Both paths preserve the original source-to-typed identities. The old
validator assumed paired source/typed BLOCKs or rejected a mismatched kind/span.

Recognize an empty source alias from its result's authoritative binding when the
typed root is a BLOCK; otherwise descend through the source-only wrapper. Validate
a distinct wrapper/result edge, its binding and source span, and charge source
items/depth before recursion, without
marking the shared typed root visited twice. Ordinary Boolean completion must
route an elided block result through the same condition validator. The final
canonical expression retains its existing type, symbol, operator and span checks.
Malformed bindings, statement blocks, cycles and depth exhaustion reject read-only.

This completes supported If/While conditions, match guards and Boolean operands
of existing primitive calls, including supported control flow/ascriptions/operators,
five primitive selector/result families, both receiver forms, six layouts and
primitive/Unit callees. Bounded argument restrictions remain: statements,
declarations, assignments, local returns, reference/Unit operands and new nested
calls are excluded. Existing ordinary statement-block support is unaffected.
This increment did not add numeric aliases; the subsequent
[numeric block wrapper contract](jvm-numeric-block-wrappers.md) covers them.

No typer, JVM lowering or encoded-code audit change is needed. The canonical typed
condition already generates the correct code. Preserve its instruction order,
exceptions, short circuiting, selector temporaries, stack/local bounds and frames.
TASTy projects the genuine typed shape: retained BLOCKs remain, elided wrappers do
not create new BLOCKs. Source-only aliases consume source validation limits, not
additional typed-projection depth. This is semantic compatibility, not byte
identity with Scala-produced files.

## Evidence

Seven focused regression tests cover the original rejection, shared-root mappings,
wire shape, full Code/bounds/frame equality across 852 composition/selector/
receiver/layout forms, deterministic class/TASTy output for the 480 If/composition
forms, five Unit callees, ordinary If/While/match guards and malformed bindings/
source cycles/statements with unchanged store checkpoints. The previous sprint's exact condition-block negative becomes positive.

Pinned [`genLoadTo`](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/compiler/src/dotty/tools/backend/jvm/BCodeBodyBuilder.scala#L460)
forwards empty blocks to their result; [`genCond`](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/compiler/src/dotty/tools/backend/jvm/BCodeBodyBuilder.scala#L1661)
recursively emits the condition. Independent compilation of the
same transformed source with the pinned compiler confirms the eight frozen client
expectations before testing Rust-produced output.

The runtime producer derives from the existing single-wildcard producer and wraps
76 match guards and 10 ordinary If conditions twice. It reuses all eight frozen
Java/Scala clients and their independent expectations. Original Rust class/TASTy
pairs and classes rebuilt from isolated sidecars must pass 35,504 runtime checks
with `-Xverify:all`, preserving all six original artifact hashes. The distinct
receipt is `boolean_block_wrappers`. Coverage includes both receivers/argument
positions, callee state/counts, exception order before null invocation, short
circuit traps, extrema, signed zeros and non-finite values. NaN checks classify
values and add no payload guarantee.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions boolean_block_wrappers --locked -- --nocapture --test-threads=1
```

The existing mandatory Java 21 expression target and strict shard 3 include these
tests. Keep all 38 strict targets, four assignments and the historical timing
baseline. Remeasure only the complete serial expression target and derived totals.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,277 workspace tests (57 existing ignored), 82 all-feature doctests, the
standalone compiler client (162 passing across 25 targets, 15 existing ignored),
formatting, frontend boundaries, Clippy/rustdoc with warnings denied, workflow/
strict-inventory/timing checks and git diff --check. The mandatory JDK gate runs
1,170 tests across six targets with no ignored tests and required external checks.

The full strict expression target passed 332 tests in 774.83 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent validation load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 591 tests,
no ignored tests. The three focused follow-ups, the expanded 1,721-test JVM gate
(20 targets, no ignored tests) and the aggregate all pass. All twenty-four
producer receipts and original artifact hashes match their recorded expectations.
