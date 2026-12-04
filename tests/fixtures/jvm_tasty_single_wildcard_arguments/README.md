# Single plain wildcard argument interoperability

The producer in `tests/support/single_wildcard_call_arguments.rs` derives thirteen
methods from the frozen guarded-typed source. Five `sole` methods and the dividing
`selectorTrap` use plain wildcards. Five injected-receiver methods, an Int method
and the operand of a Unit callee wrap their old matches in a single plain wildcard
match. The derived source contains exactly thirteen new `case _ =>` patterns.

All eight frozen Java/Scala clients and their expectations stay unchanged.
The shared runner authenticates original source/client SHA-256 provenance, verifies
actual Rust artifacts and isolated `-from-tasty` reconstructions with `-Xverify:all`,
and checks unchanged original artifact hashes. Both paths together perform 35,504
runtime checks. A dividing unused selector throws before a null receiver is invoked;
wide unused selectors, nested body control flow, both receiver forms/argument
positions, state/counts, primitive/Unit results and non-finite values are covered.
The distinct receipt is `single_wildcard_arguments`.
