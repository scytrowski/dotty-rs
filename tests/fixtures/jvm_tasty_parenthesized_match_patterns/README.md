# Parenthesized primitive patterns in call arguments

The producer derives the single-wildcard fixture from the frozen guarded-typed
source, then puts two parentheses around every case pattern. This exercises plain
and typed wildcards, Boolean/numeric literals, alternatives and optional guards,
including nested selector/body matches and a throwing unused selector.

Reuse the eight unchanged Java/Scala clients and the authenticated provenance
from the guarded-typed runner. Its original Rust and isolated from-TASTy paths
execute 35,504 checks with JDK 21 verification enabled and verify that the six
original artifacts are unchanged. The distinct receipt is
`parenthesized_match_patterns`; this is semantic/runtime interoperability, not
byte equality with Scala output.

Run the producer with `DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1` and
`DOTTY_CLASSFILE_REQUIRE_JDK=1` through the `jvm_tasty_expressions` test target.
