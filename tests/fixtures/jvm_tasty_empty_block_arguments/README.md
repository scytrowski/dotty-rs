# Empty primitive block arguments

Derive the existing single-wildcard producer from the frozen guarded-typed source,
then put two empty-statements blocks around each of its 52 operands in 26 calls.
Keep the expression, receiver, argument order, fields and callee expectations.

Reuse the eight unchanged Java/Scala clients and authenticated source provenance
from the guarded-typed runner. Its original Rust and isolated from-TASTy paths
execute 35,504 checks with JDK 21 verification enabled and verify that the six
original artifacts are unchanged. The distinct receipt is `empty_block_arguments`.
This establishes semantic/runtime interoperability, not byte equality with Scala.

Run the producer with `DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1` and
`DOTTY_CLASSFILE_REQUIRE_JDK=1` through the `jvm_tasty_expressions` test target.
