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
