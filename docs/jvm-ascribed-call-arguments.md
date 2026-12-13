# Exact primitive ascriptions in call arguments

Reference: Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0 and class-file major 65. Research base: main `d8bff543a9`.

432 source programs pass standalone JVM emission and fail paired JVM/TASTy
planning. Their 36 expression shapes already pass paired emission as standalone
method values. Independent standalone Rust JVM and pinned Scala-source output
each pass 83,664 runtime checks; all 432 programs have byte-identical class files
when only the explicit primitive expression ascriptions are removed. These are
baseline observations, not acceptance evidence for new paired/from-TASTy output.

Admit canonical unqualified Int/Boolean/Long/Float/Double ascriptions in existing
direct one/two-argument same-source sibling calls. Compose nested wrappers with
current literals, formals, private current-this field reads, Int arithmetic,
Boolean operators/comparisons and If conditions/branches. Preserve exact
callee categories, receiver forms, arities and primitive/Unit results.
Widening/conversions/boxing, Unit/reference argument categories, new qualified/
aliased/generic/singleton syntax and Block/local/Match/return/nested-call argument
shapes remain excluded.

1. Pin minimal five-category regressions and this contract.
2. Reuse semantic ascription validation, extend bounded argument shape and
   canonical category projection, and retain every original TYPED node.
3. Audit transparent same-category wrappers and exact TypeTree identity; verify
   bindings, malformed types, cycles/limits and unchanged stack/locals/frames.
4. Execute independent Java/Scala consumers on actual Rust pairs and isolated
   from-TASTy output, preserving original hashes and argument/exception order.
5. Update public docs and run repository/JDK/pinned Scala checks through the
   existing expression target, preserving strict inventory and assignments.

Validation extends the bounded argument shape before reusing the existing
ascription validator. That validator authenticates source/typed wrappers, spans,
explicit unqualified type syntax, canonical TypeTrees, operands and visited-node
identity. Signed call categories come from the validated callee signature. The
encoded audit charges wrapper and TypeTree items, checks their exact category,
and recursively audits the operand with unchanged instructions and peak stack.
No frontend, AST, class-file codec or standalone JVM lowering change is needed.

Eight regressions cover 432 researched forms, 600 mixed argument/result/receiver/
position combinations, 60 exact descriptor/instruction/slot comparisons and 60
conditional frame comparisons with 1,855 independent corruptions. They also
check source bindings, wrong same-width categories, malformed TypeTrees/spans,
foreign formals, repeated/cyclic nodes, depth/item limits, canonical signed call
types, TYPED placement, deterministic output, renamed/reordered declarations and
explicit exclusions. All rejection checks leave the semantic store unchanged.

The new source fixture wraps the previous conditional-call API in nested explicit
ascriptions, including operands, conditions and both argument positions. It reuses
that fixture's independent Java/Scala consumers and pins their hashes instead of
copying their implementations. Each consumer passes 73,212 checks on actual Rust
pairs and isolated from-TASTy output (292,848 total); all six original hashes stay
unchanged. Coverage includes all five categories, exact floating bits, wide slots,
primitive/Unit results, state/aliasing, argument order, call counts, selected/skipped
exceptions and null precedence. Separately compiled Scala-source reference
output passes the same expectations; its hashes are kept separate from Rust
producer evidence. The receipt explicitly identifies the ascribed-argument fixture.

The full strict expression target passed 224 tests in 461.08 seconds locally
with pinned Scala/JDK and serial libtest execution during the validation rerun.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

Int bitwise conjunction now composes with the argument subset through
[the mask argument extension](jvm-int-mask-call-arguments.md).

Empty numeric source blocks inside these ascriptions are now covered by
[the numeric block wrapper extension](jvm-numeric-block-wrappers.md).

Canonical primitive/Unit ascriptions around a whole sibling-call result are
subsequently covered by [the result ascription extension](jvm-ascribed-call-results.md).
