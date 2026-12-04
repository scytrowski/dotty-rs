# `dotty-parser` design for Scala 3.9.0

Status: incremental parser implementation. This document describes the
shared token/AST boundary and supported grammar increments; it does not claim
full Scala grammar coverage. Start with the
[parser guide](../crates/dotty-parser/src/guide.md) for runnable usage and the
[documentation map](README.md) for validation and compatibility evidence.

The source-language target is Scala 3.9.0, pinned to revision
`777528f19a58e794c9954a42f433373472ec57f8`. The parser does not read or emit
TASTy; the semantic pickler's 28.9.0 output is a separate compatibility
surface. Versioned parser behavior must be compared with the pinned Scala
release rather than inferred from a newer compiler.

## Boundary and dependency direction

The source frontend is layered as:

```text
SourceText + dotty-core::TokenSource
                    |
                    v
              dotty-parser
                    |
                    v
             AstArena<Untyped>
```

The parser's only production dependency is `dotty-core`. Parsing consumes its
source, token, name and untyped AST contracts rather than performing symbol
resolution, type checking, class loading or TASTy decoding. The concrete lexer
is replaceable because the parser consumes the shared `TokenSource` contract.
Parser unit tests use in-memory token sources; `dotty-lexer` is a dev dependency
for the runnable guide, and integration tooling combines the real lexer and
parser outside the production boundary.

## Parser state and ownership

`Parser<'src, 'names, S>` owns the cursor, source view, source ID, untyped AST
arena, parse context, diagnostics, and known parser names. It borrows the
session's `NameInterner`. `SourceId` is supplied by the compilation session;
the parser does not allocate or reinterpret source identity. `ParserFeatures`
is carried in the context as a separate policy for future dialect- or
feature-dependent grammar.

The public compilation entry point is:

```rust
parse_compilation_unit(source, source_id, tokens, names) -> ParseResult
```

`ParseResult` contains the arena, a root `TreeId<Untyped>`, and accumulated
parser diagnostics. Syntax errors are represented both by diagnostics and,
where recovery needs a tree-shaped placeholder, by `UntypedNode::Error`.

`ParseResult::call_names` pairs the name token of a direct parenthesized call
with its application tree. For `a.take(42)` the range covers only `take`.
Ranges use UTF-8 byte offsets and include the delimiters on backquoted names.
Entries are in source order and retain their tree IDs when a detached parse
is bound to a session. `ParseResult::call_arguments` retains the parentheses,
argument expression ranges and separator positions from the same parse. A
cursor between the parentheses selects the innermost closed application.
The parser records separators as it consumes them, including when adjacent
arguments contain nested calls or comments with commas. At an unfinished call,
`unfinished_at` returns the recovered application tree and the real argument
prefix, including the slot after the last comma. Its cursor range ends at EOF
or the parser's recovery boundary. The following declaration stays outside.

`ParseResult::member_names` retains bare expression identifiers, selector tokens and names of simple
value definitions and explicit constructor accessors. In `a.count = b.count`
both tokens refer to their respective selection trees, and the left selection
also refers to the assignment tree. Likewise, in `count = count + n` the
first identifier records its assignment and the second records the read site.
`selections()` stays selector-only. `term_names()` visits identifiers and
selectors in written order. `parameter_name(tree)` identifies the exact token
of a named method formal or plain class constructor parameter, including backticks. The typer
supplies the referenced symbol. `class_name(tree)` selects the written name of an ordinary
class. `parent_name(tree)` selects a simple unqualified type name from a parent tree,
including when a single argument list follows it. `constructions()` pairs that same
name token in a simple explicit `new` with its whole application tree, including
the zero-argument application of a bare `new Empty`. For a simple type identifier
in a method signature, use the position of the parameter or result type tree.
It spans the written identifier including backticks. A method with an omitted
result annotation has a synthetic type tree and supplies no result name token.

Parser tooling also exposes `parse_pattern_fragment(...)`. It parses one
standalone source pattern through the real pattern productions, requires the
fragment to end at EOF, and is not a separate pattern dialect.

## Token access and source text

Grammar code uses `Cursor` for `current`, `kind`, `at`, `advance`, lookahead,
scanner feedback, `accept`, and `expect`. `expect` records a typed diagnostic
instead of aborting the parse.

Token spelling is always recovered from `SourceText::slice(token.span)`.
The parser does not add owned strings to tokens or maintain a second lexical
cache. Names are interned only when a grammar production needs a term or type
name.

Source ranges are byte ranges in Rust. `Mark`, `span_from`, and `alloc_from`
centralize position construction. Synthetic `INDENT`/`OUTDENT` tokens are
zero-width, and EOF does not replace the end of the last real token.

`Cursor` exposes a `CursorCheckpoint` containing the explicit logical position
reported by `TokenSource` for progress guards. Recovery therefore does not
rely on token object identity or token equality and works with a source that
reuses one token allocation, including adjacent equal synthetic tokens. A
source that remains stuck is detected and terminates recovery.

## Context, soft keywords, and scanner feedback

`ParseContext` explicitly tracks Scala parser concepts from 3.9.0:

- `Location`: parentheses, arguments, colon arguments, patterns, guards,
  pattern arguments, blocks, and the default elsewhere location;
- `ParamOwner`: class, case class, method, type, higher-kinded parameter,
  given, and both extension positions;
- `ParseKind`: expression, type, or pattern.

Scoped helpers restore the previous context after nested parsing, including
recovery paths. `KnownNames` pre-interns the Scala 3.9 soft keywords `as`,
`derives`, `extension`, `infix`, `inline`, `opaque`, `open`, `transparent`,
`using`, `uses`, and `initially`. It also interns the future
feature-dependent names `into`, `erased`, `tracked`, and `update`. The lexer
still emits all of these as identifiers;
parser context gives them grammar meaning only in the appropriate production.
`ParserFeatures` exposes independent switches for capture checking, erased
definitions, `into`, legacy `postfix_ops`, and experimental single-case
`match case` syntax (`sub_cases`). Capture checking is disabled by default;
the parser activates its per-unit policy for the top-level
`language.experimental.captureChecking` import (or when explicitly enabled by
the caller). A misplaced global language import receives Dotty's toplevel
placement diagnostic while still marking the compilation unit, as in Dotty
3.9. The implemented capture-checking type subset includes capture suffixes
in aliases, applied types, and template self-types; capture references/sets
(including explicit empty sets and `this` references); and pure function
arrows. Capture-aware refinements, `.rd`, and semantic capability checking
remain deferred. The other feature switches remain disabled policy boundaries
for future grammar.

The parser forwards `ColonEol`, `Indented`, `Outdented`,
`OutdentedByDelimiter`, `ArrowIndented`, and the template-specific `SelfArrow`
event through readable helpers. A self arrow suppresses a pending nested
indentation region; layout classification remains owned by the scanner while
grammar decisions remain in the parser.
Match-case regions use the same feedback contract: when braced scopes prevent
eager indentation, the parser requests a match-specific case-region indent
after `match`. This also covers Dotty's same-indent `case` clauses inside a
braced scope. Feedback indents are anchored at the first case token, and the
scanner closes the active case region before a dedented leading operator can
be consumed as part of the final case body. The scanner distinguishes case
region boundaries from outdents requested while parsing an individual case
body. Indented `match` case regions also retain their ownership when opened by
eager layout, so a same-indentation `catch` closes the match cases before the
enclosing `try` parses its handler.
A `catch` followed by a case on a later source line requests the same
case-region feedback. This decision uses the first handler token and preserves
the block body of a single multiline case, including before an argument closes.
An indented case body nested in an argument can terminate directly at the
enclosing `)` (or `}`); feedback-opened body regions are closed at that
delimiter without requiring a parser-visible `Outdent` token.
When a nested match closes immediately before a dedented infix continuation
in its enclosing case body, the scanner keeps the nested case-region outdent
but moves any enclosing outdent past the operator; this lets the operator's
right operand remain part of the outer expression.
At a known case/body boundary, the parser can request closure of the named
innermost layout region regardless of whether eager scanning or parser
feedback opened it; ordinary outdent feedback remains restricted to
parser-opened regions.
The parser balances the match region before parsing the following sibling
statement. If a matching parenthesis closes the case region first, the parser
closes the feedback state without exposing an `Outdent` token inside the
parenthesized expression.
Case-body feedback carries the source position of its `case` clause, so
subsequent statements are compared with the clause indentation rather than
the first body expression's indentation. If a nested feedback-opened region
ends at a delimiter, its synthetic indent is marked closed so a later scan
cannot mistake that consumed region for a still-open indentation level.
Feedback-opened lambda and expression bodies follow Dotty's statement-sequence
terminators as well: a closing parenthesis or nested brace may end the body
before an `Outdent` is materialized. The parser balances that scanner region
with `OutdentedByDelimiter` and leaves the delimiter for its enclosing grammar.

For supported method/value-definition RHSs and `if`/`while` bodies, the parser
likewise asks the scanner for an indentation region at `=`, `then`, `else`, or
`do` when the source continues on a more-indented line inside braces. For a
method RHS, indentation is compared with the declaration start, so a
multiline parameter clause does not hide a body indented relative to the
method's line. Indented
lambda bodies also open a region when they start with a local definition, not
only when their first token can begin an expression. These regions use the
shared expression-block statement sequence, so local definitions remain in
`Block.stats` and the final expression remains `Block.expr`. The sequence asks
for an outdent before it can mistake an enclosing `else`, closing brace, or
following member for another body statement. This is limited to those body
owners; the parser does not infer indentation or enable general layout inside
braced scopes.

The scanner classifies line-final `end name` forms as `EndMarker` tokens. At
statement-sequence boundaries the parser matches a marker only against the
last direct statement in that sequence, then extends that statement's source
span through the marker. It does not search nested branches for a later-starting
construct: for example, one `end if` after a nested pair closes the outer `if`,
as in Dotty 3.9. Nested constructs consume their own markers in their own
statement sequences; a marker for an enclosing construct is left for the outer
sequence. A repeated marker for an already-closed construct is diagnosed as
duplicate, and a marker without a matching owner is diagnosed as misaligned.
The parser does not infer layout from source indentation; it uses scanner
Outdent feedback to close the active match-case region before an explicit
`end` marker, including legacy layouts where the marker and `case` clauses
share an indentation column.
Nested feedback regions are closed by their owning indentation boundary, even
when a nested body's `Outdent` is already present before the marker; the
enclosing template then consumes its own marker and closing delimiter.

Braced statement regions retain physical-line separators even when the braces
occur inside an application or another parenthesized expression, as in an
anonymous template passed as an argument. Nested parentheses and brackets
inside that braced region still suppress their own internal line breaks. This
lets template members beginning with modifiers or contextual definitions
remain distinct without accepting same-line members that lack a separator.

## Diagnostics and recovery

Parser diagnostics retain a stable category and source range. Common parser
expectation/recovery failures use typed `ParseIssue` payloads (for example,
`ExpectedToken { expected, found }`) and expose stable text-independent codes
to corpus tooling. Typed issue families cover expression/control-flow,
value/method declarations and term parameters, class/template declarations,
modifiers and annotations, type grammar, type parameters and context bounds,
patterns, and case clauses. They retain reason-specific data instead of
preformatted messages.
Expression issues cover expected syntax and recovery reasons for arguments,
operators, lambdas, interpolations, and layout bodies.
All parser reporting sites now emit typed issues; parser diagnostics no longer
store rendered messages. The corpus report schema version 8 keys diagnostic
histograms and first-failure buckets by stable issue code. Its issue counts,
source paths, and parser outcomes retain their existing meanings; historical
schema versions are not rewritten.

For a typed `val` or `var` such as `val hidden: Int 1`, the declaration
reports `parser.declaration.expected_value_equals` at the start of the
initializer. Template, block and top-level statement lists synchronize at
the usual boundaries. They omit their separator diagnostic when the current
statement already reported that missing equals at the same expression token.
The recovered declaration retains its type and an absent RHS. A missing
separator after a complete declaration still gets its own diagnostic. When
the next token starts a declaration (including a modifier), parsing resumes
at that declaration. This also applies to typed fields without an initializer.
For `class Outer { val hidden: Int 1; val next = 2 }`, the Scala 3.9.0
parser also retains both fields and marks the literal. Its message asks for
a statement boundary, while the Rust diagnostic suggests the missing equals.

Each diagnostic preserves a source ID, source span, severity, and its typed
issue payload. `UnboundPlaceholderParameter` is reported when an expression
placeholder reaches the end of a compilation unit or expression block without
being captured by a complete expression.

The expression, type, pattern, type-parameter clause, template-body, and
package-body entry points share a limit of 64 active calls. Crossing it reports
`parser.nesting_limit_exceeded` at the first rejected operand and inserts an
error node of the corresponding kind.
Recovery skips a delimited operand iteratively so the enclosing list can
still parse subsequent elements. Siblings parsed in sequence reuse the budget.
Higher-kinded parameter clauses use the type diagnostic category and retain
an error type in the rejected parameter list.
Template bodies retain an error expression as their sole member. Their rejected
body is skipped as one delimited region, preserving enclosing members and
following definitions.
Package bodies also retain an error expression. A rejected unbraced package
header owns the rest of the file, which is consumed iteratively into that error
span. Rejected braced or indented packages preserve declarations outside their
body.

Reusable recovery sets cover statements, arguments, type arguments, case
clauses, and for enumerators. Every recovery loop checks that the token source
advances; a broken external source cannot turn recovery into an infinite loop.
Valid but not yet implemented constructs such as XML syntax produce an
`UnsupportedSyntax` diagnostic and a recoverable error tree instead of a
panic. Scala 3 quotes are parsed by the expression and type grammar described
below.

## AST root and current grammar

The public compilation-unit parser returns a real `TreeKind::PackageDef` root.
An explicitly declared package is returned directly; package-less source is
wrapped in an empty-package definition whose name is the zero-width
`<empty>` identifier. An empty valid source file therefore has an empty
`PackageDef` body and no synthetic trailing `Unit` expression. The lower-level
`Parser::compilation_unit()` helper remains an internal synthetic-block
sequence parser for expression/block and definition tests; it is not the
source-file entry point.

The supported source-unit grammar is intentionally small:

```text
CompilationUnit -> { package QualId [body] } TopStatSeq
TopStat         -> package QualId body
                 | package object objectDef
                 | import ImportExpr {',' ImportExpr}
                 | export ImportExpr {',' ImportExpr}
                 | supported top-level definition

Supported contextual definitions include modern `given` aliases and
structural instances, plus contextual `extension` method groups. Ordinary
expression uses of `extension` remain expressions unless the bounded lookahead
sees `[` or `(`.
```

Package bodies may be braced, scanner-provided indented regions, or the
unbraced outermost package form. Consecutive unbraced package headers at the
beginning of the file each require a statement separator before further
definitions. Later package clauses require a braced or indented body.
Import and export clauses preserve source
order and expand comma-separated expressions into separate `Import` or
`Export` statement trees. Their selectors retain aliases, wildcard selectors,
backquoted source names, and the narrow `given T` type-bound form. Symbolic
term names are accepted for object declarations and import selectors when the
scanner classifies them as operators rather than identifiers. Named selectors
accept both modern `as` renames and Scala 3.9's deprecated `=>` compatibility
spelling, including renaming to `_` to hide a name. Wildcard selectors accept
both `*` and the legacy `_` spelling and preserve the same wildcard selector
in the source AST.
In default Scala 3.9 mode `_` has no parser diagnostic; Dotty's
`ImportWildcard` migration warning/error is gated on `future-migration`/`future`
source versions, which the current parser does not configure. Arbitrary
top-level expressions remain unsupported; imports and exports are also
retained as statements inside supported blocks and templates.

Value definitions are preserved as statements in this root: simple identifiers use
`ValDef` (with `Modifier::Var` for `var`), while non-simple left-hand sides use
the source-level `PatDef` form. A typed `ValDef` may omit its RHS as a
declaration, as may a typed `PatDef` containing only simple identifiers. A
symbolic operator token is also accepted as a simple value name when followed
by a type annotation or assignment; it is kept in `ValDef`, matching Dotty's
source tree rather than being reinterpreted as an operator expression or a
general pattern. A `PatDef` with a complex pattern still requires `=` and
receives an error placeholder when the source is malformed;
the parser uses a zero-width synthetic `TypeTree` when no explicit type is
written.

The current expression, pattern, and literal implementation is split by
responsibility: `compilation_unit.rs` owns orchestration and statement
separators, `expr/` owns the incremental `Expr`/`Expr1` through operator- and
simple-expression pipeline, `patterns.rs` owns the source-level pattern
pipeline, `type_definitions.rs` owns source-level type definitions, `types.rs`
owns the initial simple/applied/infix type subset used by annotations, bounds,
type applications, and definitions, and
`literals.rs` owns numeric, character, and string decoding. These names describe the
current milestone; they do not claim complete Scala grammar coverage.

The currently implemented expression grammar covers:

```text
identifier, backquoted identifier
integer, long, decimal, exponent, float, and double literals
character literals
string literals and interpolated strings with simple or braced splices
true, false, null, this
(expr), (), and (a, b, ...)
`'{ expr }` and `'[Type]` quotes with braced expression splices; quoted
patterns use the same source-level `Quote` node and `SplicePattern` nodes
simple selections such as foo.bar, foo.`bar`, foo.##, and foo.+:
contextual identifier selectors remain identifiers; `.match` starts a match
clause rather than forming a `Select`, and reserved operator tokens such as
bare `=` are not accepted as selector names
simple applications such as foo(42) and foo(1, 2)
`this` and qualified `Outer.this` references, including selections from them;
`super`, qualified super, and simple mixin-qualified super
new with simple or qualified type names, constructor applications, ordered
`with`-separated parent/mixin chains, and braced or indented anonymous
template bodies after `new`
simple type applications such as foo[A] and foo[A, B]
match types with braced or indented type-case regions, including wildcard cases
opaque type aliases, including parameterized and bounded aliases
brace blocks with separator-delimited expressions
repeated `.`, `[...]`, and `(...)` suffix chaining
expression type ascriptions with the supported simple/infix type parser,
including annotation-only forms such as `value: @unchecked` and
`(tree: @unchecked)`
parenthesized `using` argument lists, including nested application clauses
indented colon arguments, including block, lambda, and case bodies; a
`ColonFollow` before an indented lambda is disambiguated from a type ascription
using Dotty's lambda-after-colon lookahead
prefix operators `-`, `+`, `~`, and `!` on the same physical line
bare symbolic operator references such as `???` and `::`, while structural
tokens such as assignment/arrow operators remain grammar delimiters
negative numeric literals using Scala's parser-level literal shape
infix operators with Scala 3.9 precedence and associativity
feature-gated legacy postfix operators (disabled by default)
ordinary assignment with bare `=`
named arguments in ordinary and `using` lists in the narrow bare-identifier form
the initial `if` and `while` expression forms, including line-broken leading-
operator conditions across comments, indented block conditions, Scala
2-compatible parenthesized conditions with braced branches, and indented
method/control-flow bodies containing supported local definitions inside
braced scopes. In legacy
parenthesized `if`/`while` conditions, only the condition is consumed before
parsing the following branch/body, so expressions beginning with parentheses
or prefix operators are not mistaken for condition suffixes
inline `if` and inline `match` source forms, retained as untyped-only AST
markers; inline expansion and typing remain deferred
`throw`, bare/value `return`, and source-level `try`/`catch`/`finally`
including indented `try` bodies with local definitions represented in a shared
expression `Block`, including scanner-feedback regions nested in braces, with
`catch`/`finally` kept outside the body boundary
legacy `do body while condition`, normalized like Dotty to a `While` whose
condition is a block containing the body followed by the condition, and whose
loop body is synthetic Unit
braced and indented `match` expressions with `case` patterns, guards, and bodies
single-case `match` expressions in the expression-only form
braced and indentation-style partial-function literals (`{ case ... }` and
an indented `case` clause sequence), including as application arguments
for-comprehensions with generators, case generators, aliases, guards, and
`yield`/`do` bodies
final `expr*` splices in parenthesized argument lists, normalized as
`Typed(expr, _*)`; experimental multiple-spread syntax is not enabled
simple `val`/`var` definitions with inferred or explicit types, declarations
without an RHS, and full-expression RHS values
pattern definitions with tuple, extractor, binder, and infix-pattern LHSs
method definitions with source-ordered type- and term-parameter clauses,
supported type-expression return types (including a colon
on the following line when it directly introduces the result type),
declarations, and expression RHSs. A line separator is consumed only when a
result-type colon follows it, so unrelated statement boundaries stay intact.
parameter nodes are represented as `ValDef`; ordinary and named `using`
clauses, inline parameters, default parameter expressions, and indented method
bodies are supported. The soft name `inline` remains a parameter name when
followed by `:`. `DefDef` keeps its existing flattened type-parameter and
term-clause fields, plus an optional source-order index for methods that
interleave the two kinds of clause; this preserves empty term clauses without
duplicating AST nodes.
Final repeated parameter types (`T*`, including applied types such as
`List[T]*`) are represented as source-level `PostfixOp` type trees. The parser
diagnoses repeated parameters in `given`/legacy `implicit` clauses and those
followed by another parameter in the same clause.
Primary-constructor parameters preserve source annotations and the supported
`private`/`protected` visibility and Dotty's ordinary hard and contextual
modifiers (`abstract`, `final`, `implicit`, `lazy`, `override`, `sealed`,
`inline`, `transparent`, `open`, and `infix`) in class-parameter contexts;
explicit `val`/`var` accessor metadata remains context-sensitive. As in
Dotty's untyped tree, `sealed` and `open` are consumed but not retained on the
parameter. Feature-gated modifier syntax continues to follow the parser's
configured feature policy.
Annotations on ordinary method parameters are also preserved. These prefixes
are not treated as a blanket set of modifiers valid for every parameter kind.
In `using` clauses, the named-parameter lookahead also recognizes annotation
and supported modifier prefixes (including constructor `val`/`var` accessors),
while a bare `using T` remains an anonymous context parameter.
Ordinary named method and non-accessor class-constructor parameters also
support by-name types (`x: => T`), including Scala 3.9's deprecated Unicode
arrow alias (`x: ⇒ T`). The parser represents these with the shared
`ByNameTypeTree`, wrapping the supported type grammar after the arrow; this is
source syntax only and does not lower the parameter to a thunk. By-name
arguments in ordinary function types remain a separate grammar production.
class, trait, object, case class, case object, and enum definitions with type
parameters, primary constructor clauses, simple `extends` parent applications
including parenthesized function-type parents (with union/nullability in their
parameter or result types) and parameterized enum-case parents, comma/`with`
parent lists, `derives` and capture-checking `uses` clauses, basic
`cap`/qualified capture references, self values (`self =>`, typed self types),
and braced or indented template bodies. The class/trait/case/enum distinctions
are preserved in definition metadata; case objects remain `ModuleDef` trees.
Singleton enum cases are represented as `ModuleDef` trees with the distinct
parser-generated `Modifier::EnumCase`; comma-separated singleton cases remain
one `PatDef` with the source identifiers in order. The synthetic primary
constructor and template body remain parser-level structure. Singleton cases
preserve `extends` parents, including constructor applications, in
`Template.parents`. Parameterized enum cases are represented as
`TypeDef(Template(...))` with `Modifier::EnumCase`;
their type parameters and constructor clauses reuse the `ParamOwner::CaseClass`
policy, including accessor/private-local metadata. Type-only cases such as
`case Empty[T]` have no value-parameter clauses.
Parameterized case templates populate `Template.parents` through the same
parent/constr-app parser used by classes; parent order and constructor
applications are preserved. Scala 3.9 does not allow per-case template bodies
or per-case `derives`/`uses`; `caseTemplate` only parses optional `extends`
parents. `derives` and ordered `uses` are parsed at enum/template level. Direct enum cases accept source annotations and
`private`/`protected` visibility, including qualified visibility; the metadata
is attached to the existing `ModuleDef`, `PatDef`, or `TypeDef` shape without
introducing a new enum-case node. Annotations or modifiers after the case name,
and semantic visibility checks, remain deferred.

Qualified `private[...]` and `protected[...]` access modifiers accept ordinary,
backquoted, and non-reserved symbolic identifier names. Qualifier spellings
remain in the current source-metadata name representation, with `[this]`
preserved distinctly; this syntax support does not change namer visibility
resolution or the shared `VisibilitySyntax` contract.

`package object name` is parsed as the existing `ModuleDef(Template(...))`
shape, with a parser-generated `Modifier::PackageObject` preserving the source
distinction Dotty records with its package flag. Its members use the same
supported object-body grammar, including braced and scanner-provided indented
bodies. Package objects are accepted only at compilation-unit or package-body
top-stat positions; occurrences in ordinary blocks or templates report an
unsupported-syntax diagnostic and recover through the object body. The parser
does not desugar package objects or resolve package scope; malformed names
recover through the normal object-definition path.

Constructor parameters preserve Dotty's parser-level role combinations:
explicit `val`/`var` parameters are accessors, while plain class and later
case-class parameters retain the `ParamAccessor`/`PrivateLocal` metadata needed
by later phases. This metadata describes constructor roles, not source-level
visibility.
simple type aliases and abstract type declarations with lower and/or upper
bounds, including symbolic operator names such as `:*`, `==`, and `::` when
they do not collide with reserved type-grammar tokens; value and method
operator names remain handled by their separate declaration productions
type references accept non-reserved symbolic spellings such as `::`, `=:=`,
and `<:<` in simple, qualified, and applied type positions, including symbolic
class names and constructor type references; this does not add general infix
type parsing beyond the separately documented subset
parenthesized type grouping and tuple types, represented by the shared
`Parens` and `Tuple` source nodes; tuple elements use the supported full type
expression subset and compose with applied types

Quotes reuse the shared `Quote` tree: braced bodies use expression/block
parsing and bracketed bodies use type parsing. A single expression in a quote
is stored directly as its body; a multi-statement body remains a `Block`, and
an empty quoted block preserves Dotty's zero-width empty `Block` shape. Braced
`${...}` and `$name` splices inside expression quotes produce `Splice`; the
braced form parses its contents as an expression block. In pattern context,
Dotty's parser likewise represents the quote syntax as `Quote`, with `$name`
and `${pattern}` represented by `SplicePattern`; its `QuotePattern` node is a
later typed-tree representation and is not synthesized by this source parser.
Legacy `$` splices
inside quoted types are consumed for recovery and diagnosed as unsupported,
matching Scala 3.9's rejection. This implements syntax only, not staging or
type-checking semantics.

ordinary function types (`A => B`, parenthesized and tuple parameter lists,
and `() => R`), represented by the shared `Function` node. Ordinary
parenthesized function types also support named typed parameters such as
`(x: A, y: B) => C`; each parameter is a direct `ValDef` child with a term
name, a full currently-supported `type_expr()` type, no RHS, and default
metadata. Backquoted parameter names and nested ordinary/context function
types are preserved. With `ParserFeatures::erased_definitions` enabled,
ordinary named function types also accept the Scala 3.9
`(erased x: A) => B` form. The parameter remains a plain `ValDef`; erasure is
recorded positionally in `FunctionWithMods.erased_params`, while the outer
function has no `Erased` modifier. Function arrows associate to the right and bind below
the supported union/intersection type operators, so function types compose
with applied, tuple, union, and intersection types. Context-function types
(`?=>`) also support named typed parameters such as
`(ctx: Context, req: Request) ?=> Response`; they use the same direct `ValDef`
parameter nodes as ordinary function types. The parameters retain default
metadata without `Given`; `Given` belongs to the surrounding
`FunctionWithMods`, whose `erased_params` contains one positional boolean per
parameter (`false` for ordinary parameters and `true` for erased ones).
With `ParserFeatures::erased_definitions` enabled, context-function types also
accept named erased parameters such as `(erased x: A) ?=> B` and mixed clauses
such as `(x: A, erased y: B) ?=> C`. They retain the plain `ValDef` parameter
shape; `Given` remains on the surrounding `FunctionWithMods`, while
`erased_params` records erasure positionally alongside ordinary parameters.
With `ParserFeatures::erased_definitions` enabled, ordinary function types also
support the narrow Scala 3.9 leading unnamed form `(erased A, B) => C`.
Unnamed parameters remain type trees rather than `ValDef` nodes, and
`FunctionWithMods.erased_params` records `[true, false]` in source order.
This parser deliberately recognizes only one leading unnamed `erased` marker;
non-leading and repeated unnamed erased markers remain outside this increment.
Context-function types support the same narrow leading unnamed form, such as
`(erased A, B) ?=> C`. These parameters remain type trees, `Given` belongs to
the surrounding `FunctionWithMods`, and `erased_params` records
`[true, false]`; the form composes with nested ordinary and context arrows.
Named parameters can use the full currently-supported `type_expr()` subset and
compose recursively with ordinary or context arrows. Named tuple types such as
`(name: String, age: Int)` are represented by the shared `Tuple` node with
`NamedArg` children; each child preserves its term name and a full
`type_expr()` element type. With capture checking enabled, pure arrows `->`
and `?->` accept an optional `{captureRef, ...}` set before the result. The
set and result are preserved in the untyped-only `CapturesAndResult` node,
matching Dotty's parser tree; parsing does not lower this node to a retaining
annotation. Ordinary `=>` is marked `Impure` under capture checking. For
context arrows, `?=>` retains both `Given` and `Impure` under capture checking,
while pure `?->` retains only `Given`, so the two forms remain distinguishable
in the shared AST. For non-function types, `T^` and `T^{...}` use the existing
`Annotated` node with
Dotty's `retainsCap`/`retains` annotation shapes. Capture refs support
qualified term paths, reach `*`, and `.only[QualId]`; explicit empty sets
lower to `retains[Nothing]`. The oracle normalizes Dotty's generated
annotation-constructor wrappers to a `Retains` node; the explicit-empty
placeholder is normalized to no capture children, matching this parser's
`Nothing` representation. Dotty's lookahead distinguishes a capture suffix
`^` from an infix type operator, including physical line breaks. The lookahead
for a following `=>`, `?=>`, `->`, or `?->` selects the named function-parameter
path instead.
Supported
context-function types use
`FunctionWithMods` with exactly one `Given` modifier and one positional boolean
in `erased_params` per parameter (`false` for ordinary parameters and `true`
for erased ones); `?=>` is right-associative and composes
recursively with ordinary `=>`.
Ordinary parenthesized function types also support unnamed by-name parameters
in the leading-arrow `FunArgType` form, such as `(=> A) => B` and
`(A, => B) => C`. Each explicit `=> Type` parameter is represented by the
shared `ByNameTypeTree`, and strict/by-name parameters retain source order.
The wrapped result uses the full current `type_expr()` parser, so applied,
union/intersection, tuple, and nested ordinary/context/pure function types are
preserved. By-name parameters are supported in parenthesized ordinary and
context-function types. The latter use `FunctionWithMods` with `Given` on the
outer function and retain an all-`false` `erased_params` vector; the
`ByNameTypeTree` itself carries no context metadata. Named by-name parameters
and erased/by-name combinations remain deferred.
Polymorphic function types such as `[A] => A => A` reuse the shared
`parse_type_param_clause(ParamOwner::Type)` grammar and are represented by
`PolyFunction` with `TypeDef` children followed by a function-type body.
Bounds and the currently-supported ordinary, context, by-name, and feature-gated
erased function bodies compose through the existing `type_expr()` entry point.
The ordinary `=>` is required for this path and the type-lambda arrow `=>>` is
kept distinct from it. A leading type-parameter clause followed by `=>>`, such
as `[A] =>> List[A]`, is represented by the shared `LambdaTypeTree` with
`TypeDef` parameters and a body parsed through the full `type_expr()` entry
point. Nested higher-kinded clauses such as `[G[_]] =>> G[Int]` use a nested
`LambdaTypeTree` in the `G` parameter's `rhs`; the wildcard remains the shared
synthetic type-parameter `TypeDef`. Ordinary and context-function bodies
compose recursively. Type-lambda parameters preserve lower/upper bounds;
explicit `+`/`-` variance is rejected for `ParamOwner::Type`, matching Dotty,
and their bodies compose with applied, tuple,
union/intersection, ordinary function, context-function, and nested
polymorphic-function types. Ordinary polymorphic function types preserve
parser-level `ContextBounds` wrappers, including each bound's parameter name
and optional `as` alias. A context bound in a type-lambda parameter is
consumed, reported as unsupported syntax, and stripped from the source-level
tree only after the `=>>` arrow identifies the type-lambda path, matching the
current Dotty parser shape. Bounds are parsed before the context-bound suffix,
including repeated and braced context-bound forms. Empty or malformed
type-lambda clauses report diagnostics without consuming the
following type-definition boundary, including incomplete commas, nested
parameter clauses, and missing context-bound types.
parameterized type aliases and abstract declarations using the shared
`LambdaTypeTree` and higher-kinded type-parameter machinery
explicit function literals with empty, named, wildcard, and typed parameters
context-function literals using `?=>`, represented with `Given` parameter
metadata
```

The implemented selections and applications are only the simple-expression
subset above. Full selection/application grammar, named/using argument
validation, and the remaining colon-argument forms remain future work. The
vararg-splice subset is limited to a final argument under the default Scala
3.9 feature policy. Likewise, the type parser currently handles
simple, recursively applied, projected, annotated, refined, parenthesized, and tuple type names needed by
these ascriptions, type applications, and type-definition bounds, plus
Scala 3.9 `InfixType` expressions with generic symbolic and identifier
operators, match types with ordered `CaseDef` children, ordinary/context
function arrows, and wildcard type arguments with optional lower and upper
bounds. A type annotation such as `T @unchecked` is an `Annotated` type tree;
the distinct ascription form `expr: @unchecked` follows Dotty's parser shape
and wraps the expression in `Annotated(expr, annotation)` rather than creating
a `Typed` node. Repeated annotations wrap in source order. The parenthesized
scrutinee form `(expr: @unchecked) match { ... }` composes as a `Match` whose
selector is `Parens(Annotated(expr, annotation))`, preserving both source
spans independently. Match-type patterns use
`InfixType`, while results use the full
`type_expr()` entry. Match types support braced case regions, applied and
tuple case patterns, infix case patterns, wildcard cases, and bounded aliases
with an upper bound. For a bounded alias, the upper bound is stored in the
shared `MatchTypeTree.bound`; a lower bound combined with a match-type alias is
diagnosed according to Scala's parser rule. Indented case regions use the
same parser-to-scanner match-layout feedback as term matches; the scanner
remains responsible for emitting indentation and outdent tokens. The remaining
full type grammar is still deferred.
Wildcard syntax is enabled in type arguments (`List[?]` and
`List[? >: String <: Number]`), tuple-type elements (`(?, V)`), and function
type parameter/result positions (`? => ?`). A standalone `?` or `(?)` remains
an invalid type and produces a parser diagnostic. `type_expr()` parses arrows
outside the infix-type layer. Expressions, types, and patterns share the
same infix reducer. `&` binds tighter than `|`, and operators ending in `:`
associate to the right. Assignment precedence applies only to term names.
For example, the type `A += B :: C` groups as `(A += B) :: C`, while the
corresponding expression and pattern group as `a += (b :: c)`. All infix
type operators produce source-level `InfixOp` trees with type-namespace
operator names. Ordinary arrows produce `Function` trees and context arrows
produce `FunctionWithMods`.
Parenthesized
grouping and tuples preserve the shared source-level `Parens` and `Tuple`
nodes, including when nested or used as applied type arguments. Type
positions use `AppliedTypeTree`; the term-level `foo[A]` form remains
`TypeApply`. An empty `()` is not a standalone tuple type: it is accepted only
as the parameter list of a zero-argument function type. Named tuple types use
`NamedArg` children inside the existing `Tuple` node, while a following
ordinary or context function arrow continues to select named `ValDef`
parameters instead.
A path singleton type such as `x.type`, `foo.bar.type`, `this.type`,
`Outer.this.type`, `super.x.type`, or `Outer.super.x.type` is represented by
the existing `SingletonTypeTree`; its reference is parsed in the term
namespace, while an ordinary qualified type such as `foo.Bar` remains in the
type namespace. Singleton types compose with the supported applied, union, and
function type forms. Literal singleton types for strings, characters, numbers,
booleans, and `null` are represented by `SingletonTypeTree` around the existing
`Literal` tree. Type projections such as `T#Member`, `F[A]#Result`, and
repeated `#` suffixes use the existing `Select` node with type-namespace
names and `is_type_projection` set on each `#` selection, including projections from parenthesized structural types such as
`({ type L = A })#L`. The parser preserves `This` and `Super` references
syntactically; it does not resolve enclosing classes or superclass targets.
An empty
context-function parameter list (`() ?=> R`) is invalid and produces a
focused parser diagnostic. The `derives` clause
intentionally keeps its narrower
qualified-identifier grammar, so `derives Eq[A]`, `derives Eq | Show`, and
parenthesized derives types remain rejected until that grammar is expanded.

Method definitions are statement-level `DefDef` trees. Their RHS is parsed as
a complete expression, so local `val`/`var` and `def` statements can be kept
inside a brace or indented `Block`; a typed declaration without `=` has no
RHS. The shared definition-prefix layer now preserves source annotations,
hard modifiers, the supported soft modifiers, and private/protected visibility
including qualifiers on the definition nodes. It deliberately does not yet
handle constructors, context-type shorthand outside parameter clauses, or the
remaining definition forms. Legacy `(implicit ...)` method and constructor
parameter clauses are retained as source clauses with the `Implicit` modifier;
as in Scala 3.9's default source mode, they are not rewritten to `using`.
The parser does not currently model Scala's future-source migration warnings.
Unsupported parameter forms produce an explicit unsupported-syntax diagnostic
and synchronize at the closing parenthesis.

Type definitions are statement-level `TypeDef` trees. The implemented subset
covers simple aliases (`type A = B`), abstract declarations, lower and upper
bounds, backquoted type names, and one flat higher-kinded parameter clause
(`type F[A] = A`). Parameterized declarations preserve their parameters in a
shared `LambdaTypeTree`; an abstract declaration with no explicit bounds uses
the existing zero-width `TypeBoundsTree` representation. The supported
recursive applied-type and type-projection subset is represented by
`AppliedTypeTree` and type-namespace `Select` nodes; wildcard arguments use
`TypeBoundsTree` with optional `low` and `high` children. Annotated types use
the shared `Annotated` node and reuse the definition annotation grammar; the
annotation binds to the immediately preceding simple/parenthesized type before
the supported union/intersection layers. Path
singleton aliases use `SingletonTypeTree` and preserve the term-valued path
that precedes `.type`; literal singleton aliases use the same node around a
decoded `Literal`. Unions and intersections use `InfixOp` with `&` binding
tighter than `|`. Refined types use the shared `RefinedTypeTree`; the initial
subset supports abstract, aliased, and upper-bounded `TypeDef` members in
source order, in braced bodies and colon-introduced indented bodies, including
the parentless `{ type X }` form. Parentless
refinements use a zero-width `TypeTree` only as the non-optional AST parent
placeholder and do not create a semantic refinement scope. Declaration-only
`val`, `var`, and `def` members reuse the shared `ValDef` and `DefDef` nodes.
As in Scala 3.9's `refineStatSeq`, annotation/modifier-prefixed members,
class-like members, term members with right-hand sides, and methods with
default arguments produce diagnostics and are omitted from the retained
refinement list; recovery still reaches following members. Annotations on the
refined parent type are a separate supported form. Further refined type
members, capture-checking refinements, and other full type forms remain
deferred.

Type-parameter clauses preserve Scala 3.9 context bounds in the existing
`ContextBounds` / `ContextBoundTypeTree` nodes, including explicit lower/upper
bounds, braced multiple bounds, and `as` aliases. The owner policy follows
Dotty: method, class/case-class, given, extension-prefix, and polymorphic
function type parameters accept context bounds; higher-kinded parameters do
not. The parser retains this source structure and does not synthesize evidence
parameters.

### Class-like definitions and templates

The initial class-like definition layer parses `class`, `trait`, and `object`
statements into the existing untyped AST. Classes and traits use
`TypeDef(Template(...))`; objects use `ModuleDef(Template(...))`. A trait is
marked with the parser-level `Modifier::Trait`, so the source distinction is
not inferred from constructor shape or body contents.

The supported subset preserves class type parameters, primary constructor
term-parameter clauses, simple `extends` parent types, constructor arguments,
and comma/`with` parent lists. Primary-constructor annotations and an optional
`private`/`protected` access modifier (including a qualifier) are stored on the
synthetic constructor's `DefDef`, separately from the class's definition
metadata. Scala 3.9 trailing commas before `)` are
accepted in ordinary named term-parameter clauses for constructors and
methods. The same trailing-comma rule applies to ordinary and `using`
parameter clauses; a same-line comma immediately before `)` is diagnosed.
Parent constructor syntax remains source-level
`Apply(Select(New(parent), <init>), args)`; resolving the parent or its
constructor is a later semantic phase. When the shared AST requires a
constructor for an otherwise empty class-like template, the parser allocates
a synthetic `<init>` `DefDef` and preserves the source parameter structure
there.

Braced and scanner-provided indented template bodies retain every member in
source order, including nested definitions and expressions. A self value is
stored in the existing `Template.self_val`; its source-level `ValDef` carries
`PrivateLocal`, matching Dotty's parser tree. The current type subset accepts
simple qualified and compound `InfixType` self types. This is deliberately
different from an expression block, whose last expression is its result. Layout
classification remains owned by the scanner; the parser only feeds back the
`ColonEol`, `Indented`/`IndentedFrom`, `Outdented`, and `SelfArrow` events
needed to delimit a template region. For a multiline class-like header, the
parser supplies the declaration-start offset when requesting the template body;
this lets the scanner compare body indentation with the declaration rather
than the final continued parameter-clause line. The parser preserves `derives`
and ordered `uses` metadata in `UntypedTemplateMetadata`; it does not perform
derivation or semantic capture checking. Sequence capture references, `.rd`
forms, auxiliary constructors,
and semantic template processing remain future work. Direct enum-case
annotations, access modifiers, and qualified visibility are preserved as
definition metadata; constructor-level annotations/modifiers after the case
name remain deferred. Scala 3.9's `enumCase` delegates post-name annotations
and access modifiers to the primary-constructor grammar for individual cases;
they belong on the constructor node. Per-case `derives`/`uses` and per-case
template bodies are not Scala 3.9 syntax. The parser reports bodies as
unexpected and recovers past rejected braced or indented bodies so following
enum cases remain available.

### Contextual definitions

The implemented `given` subset follows the Scala 3.9 source parser's node-kind
matrix:

```text
given T = rhs                  -> ValDef
given name: T = rhs            -> ValDef
given name: T                  -> DefDef(rhs = None), at a statement boundary
given [A] => T = rhs            -> DefDef
given [A]: T = rhs              -> DefDef
given name[A]: T = rhs          -> DefDef
given name[A](using x: X): T = rhs -> DefDef
given (using ctx: Ctx) => T = rhs -> DefDef
given [A] => (using ctx: Ctx) => T = rhs -> DefDef
given T => U = rhs              -> DefDef(using x$1: T)
given (T, U) => V = rhs         -> DefDef(using x$1: T, x$2: U)
given T: body                  -> ModuleDef(Template(...))
given name: T: body            -> ModuleDef(Template(...))
given [A] => T: body            -> TypeDef(Template(...))
given A with B                  -> ModuleDef(Template(parents = [A, B]))
given A(), B                    -> ModuleDef(Template(parents = [A(), B]))
given A with                    -> ModuleDef(Template(parents = [A], body = ...))
given A with B with              -> ModuleDef(Template(parents = [A, B], body = ...))
```

Anonymous givens use the canonical empty interned term name; the parser does
not synthesize a `$given_N` spelling. Unparameterized non-inline aliases carry
Dotty's parser-added `Given`, `Final`, and `Lazy` metadata where applicable.
Parameterized and `inline` aliases are represented as `DefDef` trees, and
structural bodies reuse the ordinary `Template` machinery. Given conditions
support type parameters, named or anonymous `using` clauses, anonymous
parenthesized context types, and `GivenType => GivenSig` chains. Context-type
parameters use Dotty's deterministic synthetic `x$N` names and retain `Given`
metadata. Old-style abstract named givens are parsed as `DefDef` nodes with
`rhs = None` when they end at a statement boundary, matching Dotty's
spanless `EmptyTree` RHS through the shared AST's optional RHS. Dotty's
migration warning for this deprecated syntax is not currently modeled.
Structural givens preserve constructor applications and comma- or
`with`-separated parent lists in the shared `Template`. As in Scala 3.9,
`with` followed on the same line by a parent continues the parent list, while
a line-final `with` (or `with {`) introduces the legacy template body. For an
indented body, the parser requests the scanner's indentation feedback at
`with` and then delegates to the shared template-body parser. A missing body
is diagnosed without consuming the following outer statement. Other legacy
migration syntax and semantic resolution remain outside the parser.
As in Dotty 3.9, the arrow following a given type-parameter clause is optional;
named generic signatures may place type and `using` parameter clauses before
the colon that introduces the given type.

An extension is represented by the existing `UntypedNode::ExtensionMethods`
wrapper. Its parameter clauses remain in source order: leading type parameters,
leading `using` clauses, exactly one ordinary receiver, and trailing `using`
clauses. The wrapper's methods preserve `DefDef` and `Export` members in source
order. Extension receiver parameters are ordinary `ValDef` parameters, not
constructor accessors. Braced and scanner-provided indented bodies are
supported; a colon directly after the extension header is rejected according to
the Scala 3.9 grammar. Ordinary clauses after the receiver and non-method body
members are diagnosed. This is source structure only: no given synthesis,
extension lowering, symbol creation, or semantic resolution is performed.

### Definition prefixes and source metadata

Definitions share a parser-owned prefix step before dispatching to `val`,
`var`, `def`, `type`, `class`, `trait`, `object`, `case class`, `case object`,
or `enum`. Direct enum cases have an additional prefix boundary: annotations
and `private`/`protected` visibility are parsed before `case`, including
qualified visibility such as `private[pkg]`. Invalid enum-case modifiers are
diagnosed and do not change the existing node-kind matrix: singleton cases
remain `ModuleDef`, comma-separated singleton cases remain one `PatDef`, and
parameterized or parented cases remain `TypeDef(Template(...))` with
`Modifier::EnumCase`.
The current subset
preserves annotations, source order for hard modifiers (`abstract`, `final`,
`sealed`, `implicit`, `lazy`, and `override`), supported soft modifiers
(`inline`, `transparent`, `open`, `infix`, and contextual `opaque` for type
definitions), and `private`/`protected`
visibility with an optional qualifier. The prefix is recognized only in a
definition position; soft words remain ordinary identifiers everywhere else.
Duplicate modifiers and malformed annotations produce diagnostics while
retaining a recoverable source tree.

The resulting `Modifiers` value is parser metadata, not a resolved symbol-flag
set. It is attached to the existing definition nodes, including
`ModuleDef.metadata`, so later phases can distinguish source syntax from
semantic resolution. Enum definitions use `TypeDef(Template(...))` with the
parser-level `Modifier::Enum`; this preserves enum identity without adding a
new shared tree kind. Annotation trees use the source-level
`Apply(Select(New(type), <init>), args)` shape. The implemented annotation-type
subset includes parenthesized types with nested annotations, such as
`@(deprecated @companionMethod)`, preserving the source parentheses and nested
`Annotated` tree without treating arbitrary expressions as annotation types.
Enum-case constructors also
preserve post-name annotations and optional `private`/`protected` access in the
synthetic constructor's `Modifiers`. Visibility written before `case` remains
on the case definition and is independent of constructor visibility. This
constructor prefix is intentionally limited to annotations followed by an
optional access modifier; other post-name modifiers are rejected. Parameter
and type-parameter annotations, enum-case bodies, and feature-dependent
`erased`/`tracked`/`into`/`update` modifiers remain deferred. `opaque` is
recognized only before a type definition; it remains an ordinary identifier
in other positions.

String interpolation uses the scanner's `InterpolationId`/`StringPart` protocol
and the existing `InterpolatedString` node. Parts remain source-level literal,
identifier, and braced `Block` trees in source order; semantic expansion to
`StringContext` and interpolator-specific behavior are outside the parser.
Literal-fragment spans follow Scala 3.9's decoded-length rule, including
escaped dollars and escaped quotes. The final fragment includes the closing
quote delimiter. A following operator or block belongs to the enclosing
grammar. In pattern context, a braced splice parses its contents with
the pattern grammar; a wildcard such as `${_}` therefore does not enter
expression placeholder tracking.

The current source-level pattern grammar is layered as:

```text
Pattern -> Pattern1 -> Pattern2 -> InfixPattern -> SimplePattern
```

It covers identifiers and `_`, character/string/numeric literals including
negative numbers,
parentheses and tuples, syntactic selections including `this.member`,
`Outer.this.member`, and `super.member`, extractor-shaped `Apply`/`TypeApply`
trees, `@` binders,
typed patterns whose type uses the current `refinedType` subset (including
qualified types with annotations such as `T @unchecked`), precedence-aware
infix patterns, `|` alternatives, and named extractor arguments. A type
annotation remains an `Annotated` type child of the pattern's `Typed` node;
the parser preserves syntax only and does not assign unchecked semantics. In
a case-clause context an alternative may continue on the line after `|` when
the next token starts a pattern. A trailing
variable or wildcard followed by `*`
inside extractor arguments is represented as `Typed(pattern, Ident(_*))`,
matching Dotty's parser tree; sequence markers elsewhere remain invalid.
Scala `given T` patterns are represented as a `Bind` with the parser-level
`given` marker, containing a typed wildcard; the parser does not resolve a
contextual value or type.
Extractor-looking source patterns intentionally remain `Apply`/`TypeApply`;
semantic `UnApply` lowering belongs to later phases. Quoted patterns preserve
Dotty's parser-level `Quote` plus nested `SplicePattern` representation;
`QuotePattern` construction and staging semantics remain later-phase work.
Interpolated strings are also accepted as patterns and reuse the source-level
`InterpolatedString` node, preserving literal parts and simple/braced splices;
braced splice contents use `Pattern`, not `Expr`, so `_` remains a wildcard
pattern rather than an escaping expression placeholder. Interpolator expansion
and pattern semantics remain outside the parser.
XML patterns, remaining refined-type forms, remaining definition forms and full
template semantics, other legacy given migration syntax, remaining control flow (`do`/`while`),
and staging semantics remain follow-up increments. Legacy `macro expr` syntax
is retained in the untyped AST as a `MacroTree`; macro expansion and semantic
desugaring are not performed by the parser.
Braced `${...}` macro splices are parsed as source-level `Splice` nodes,
including in inline definition bodies, matching Dotty's `isSplice` path.
Within those braced splices, legacy quote identifiers such as `'value` are
accepted as identifier references, as required by Dotty's `quoteId` production.
This does not validate inline ownership, expand the splice, or implement
staging semantics; unbraced `$name` remains an ordinary identifier outside a
quoted body.

The initial match layer parses braced and indented `case` regions, including
patterns, optional guards (including line breaks between a pattern and its
`if` guard), and expression bodies. Case bodies are represented as source-level
`Block` nodes, and extractor-looking source patterns remain
`Apply`/`TypeApply` until later semantic lowering. Full case-clause features
and pattern semantics remain future work. A `match` clause may continue its
selector across intervening newline tokens, as in a multiline method chain;
the parser only consumes those separators when the next token is `match` and
does not cross an intervening layout boundary such as `Outdent`.

Nested match and case-body boundaries are closed by their active scanner
`Indent` region, not by treating every encountered `case` as belonging to the
innermost match. For parser-feedback match/catch case regions, the parser names
the exact region when its case-list production ends. This grammar-owned closure
can occur at the same indentation as the `case` clauses (for example, a
following local definition in a braced scope); it is distinct from a generic
physical outdent. Eager layout tokens and case-body regions continue to use
their own scanner layout boundaries. This keeps nested regions from being
closed by a sibling match while avoiding dependence on strictly decreasing
indentation for a feedback-owned case list.

The complete-expression boundary also recognizes the initial explicit function
literal subset:

```text
Expr -> function literal | Expr1
function literal -> FunParams `=>` Expr
                  | FunParams `?=>` Expr
block-result -> `implicit` id [`:` InfixType] `=>` Block
```

Single parameters may be written without parentheses; parenthesized parameter
lists may be empty, typed, or contain wildcard parameters. A missing parameter
type is represented by a zero-width synthetic `TypeTree`, and wildcard
parameters receive parser-local generated names because the shared AST models
lambda parameters as `ValDef`. Context-function parameters retain
`Modifier::Given` metadata. The body is a complete expression; an indented
body or the remaining region of an enclosing block is represented using the
existing block-body convention. Polyfunctions use the shared `TypeDef` and
`TypeBoundsTree` representation for their type-parameter clause. Expression
placeholders create synthetic `ValDef` parameters and lower to ordinary
`Function` nodes when the enclosing expression is complete; Dotty's internal
`WildcardFunction` node is not exposed by the Rust AST. Erased parameters in
function literals remain future work. The parser also recognizes Dotty's
Scala-2-compatibility block-result form `implicit id [: InfixType] => Block`
inside block statement sequences; it records `Modifier::Implicit` on the
parameter and keeps the body as a `Block`. Migration warnings remain outside
the parser's current diagnostic policy.

The initial polymorphic and placeholder-function subset covers:

```text
[A] => (x: A) => x
[A >: Lower <: Upper] => (x: A) => x
_ + 1
foo(_, 1)
_.name
```

Type-parameter bounds currently accept simple, qualified, recursively applied,
annotated, and refined type names, plus the supported generic infix-type
forms. Remaining refined-type forms and other full type forms remain
deferred and produce a parser diagnostic in this milestone. Upper-bounded
match-type aliases are supported when their right-hand side is a match type;
lower bounds cannot be combined with that alias form.

Placeholder parameters are scoped to the complete expression that contains
them. A nested expression such as `foo(bar(_))` therefore creates the
placeholder function inside `bar(_)`, rather than wrapping the outer call.
Generated names and the Scala compiler's `WildcardFunction` kind are
normalized by the differential oracle.

There is one definition-specific exception: Dotty parses the deprecated
`var name: T = _` spelling as an uninitialized mutable-variable initializer,
not as an escaping expression placeholder. The parser normalizes that bare
typed-`var` RHS to the source wildcard identifier. This does not reclassify
ordinary expression placeholders, immutable `val` initializers, or untyped
`var` initializers; Dotty's migration warning is outside the parser diagnostic
policy.

An `if` without an `else` uses a zero-width synthetic
`Literal(Constant::Unit)` in the shared `If<P>::else_branch` slot. This is the
smallest representation compatible with the current AST contract for Dotty's
absent `EmptyTree`; the oracle omits that synthetic child when normalizing the
tree.

## Operator metadata

The operator-expression pipeline is layered as postfix/operator expression,
infix expression, prefix expression, and simple expression. Prefix support is
limited to `-`, `+`, `~`, and `!`; infix reduction uses Scala 3.9 precedence,
left/right associativity, and mixed-associativity diagnostics. Operators
ending in `:` are right-associative. Legacy postfix syntax is represented by
`PostfixOp` only when `ParserFeatures::postfix_ops` is enabled. Assignment,
the initial `if`/`while`, `throw`, `return`, `try`/`catch`/`finally`, match
clauses, for-comprehensions, ascriptions, and the initial using/colon argument
forms are implemented above this layer. Full types, argument validation,
remaining colon forms, and the rest of the higher-level expression grammar
remain future work.

Braced and indentation-style partial-function literals use the same
source-level `Match` node and `CaseDef` clauses as Dotty 3.9. Dotty's selector
is `EmptyTree`; the current shared Rust `Match` node requires a selector ID,
so the parser uses a zero-width synthetic Unit literal, which the oracle omits
from normalized children. Indentation boundaries are taken from scanner
`Indent`/`Outdent` tokens and scanner feedback, not reconstructed from source
whitespace in the parser.

## For-comprehensions

The parser implements the Scala 3.9 source-level for-comprehension subset:

```text
ForExpr -> Enumerators ('yield' | 'do') Expr
Enumerators -> Generator | Guard | Pattern1 '=' Expr
Generator -> ['case'] Pattern1 '<-' Expr
```

Generators deliberately use `Pattern1`, not the full alternative-pattern
production. Ordinary generators use `GenCheckMode::Check`; `case` generators
use `GenCheckMode::FilterAlways`. Better Fors is active for the pinned Scala
3.9 target, so leading aliases are accepted before the first generator, while
the parser still requires a generator eventually. Aliases are represented as
`GenAlias`, never as ordinary assignment trees, and guards remain ordinary
expression trees in their exact enumerator order.

An `Outdent` consumed while finishing a nested indented expression also
separates that expression from the next member of an enclosing braced template.
The parser preserves this boundary rather than requiring a second newline
separator; this matters for multiline `match` members followed by another
member or a matching `end` marker. The scanner remains responsible for
deciding whether an outdent exists.

Parenthesized, braced, and indentation-based enumerator regions are supported,
including the wrapped legacy form whose body has no explicit `do`. The parser
emits `ForYield` or `ForDo` directly and does not desugar comprehensions into
`map`, `flatMap`, or `withFilter`; that belongs to a later lowering phase.
When enclosing parentheses suppress scanner newline tokens, a physical line
break before a simple identifier or wildcard generator/alias is still treated
as the enumerator separator, matching Dotty's `InFor` separator region. A
wildcard at that boundary is not consumed as the legacy eta-expansion suffix.
The parser does not reinterpret a line break after an infix operator as such a
separator.
An indented body after `do` or `yield` uses the shared statement-sequence
parser, so local definitions and a final expression form a `Block`. The parser
uses scanner feedback when such a body is nested in a braced scope and consumes
its matching outdent without absorbing the following outer statement. Inline
bodies remain ordinary expressions. In the wrapped legacy form without `do` or
`yield`, newlines after the closing enumerator delimiter are preserved until
the body parser can request indentation feedback; this allows an indented body
to begin with a local definition or statement sequence.

## Scala parser oracle

`tools/scala-parser-oracle` is pinned to Scala 3.9.0, JDK 25, and sbt 2.0.9.
It invokes the compiler parser in expression mode by default, the real
`Parser.pattern()` entry in pattern mode, or the real `Parser.compilationUnit()`
entry in compilation mode. Historical expression-mode block fixtures remain
available in `block` mode. Every mode emits a deterministic JSON view containing
`kind`, `span`, `name`, `literal`, `operator`, `apply_kind`, parameter-clause
boundaries, and `children`. It does not compare
compiler `Tree.show` output. Nodes without a source span are omitted from the
normalized child list; this removes compiler-only synthetic qualifiers such as
the implicit qualifier of `this`. The empty compiler tuple is normalized to
the current Rust unit-literal shape.

`tools/parser-smoke-dump` is a separate development package that combines
`dotty-lexer` with `dotty-parser` and emits the same normalized view. It does
not alter the parser's production dependency direction. Run the focused
differential check with:

```text
tools/scala-parser-oracle/compare.sh
```

Scala source spans are UTF-16 offsets; the comparison script converts them to
Rust UTF-8 byte offsets before comparing. The ASCII fixtures are tiny on
purpose and cover the implemented simple-, operator-, initial `Expr1`, and
source-pattern subsets, including `super`, `new`, type applications, suffix
chains, brace blocks, prefix operators, negative literals, infix
precedence/associativity, assignment, named arguments, `if`/`while`,
for-comprehensions, match and case clauses, value, pattern, and method
definitions,
binders,
type aliases, abstract type bounds, typed patterns, extractor applications,
infix patterns, alternatives, and
named pattern arguments. Pattern fixtures live under
`tools/scala-parser-oracle/fixtures/patterns/`; statement-bearing definition
fixtures live under `tools/scala-parser-oracle/fixtures/definitions/` and are
run in block mode; source-unit fixtures live under
`tools/scala-parser-oracle/fixtures/compilation/` and are run in compilation
mode. `compare.sh` runs all four modes. The empty compilation unit is the one
intentional normalization boundary: Dotty exposes `EmptyTree`, while the Rust
source parser always exposes its documented empty `PackageDef` root.
The same command is available
as the manually dispatched `Scala 3.9 parser oracle` workflow in
`.github/workflows/parser-oracle.yml`. A normalized Scala/Rust mismatch fails
that workflow; it is intentionally not part of the automatic push/PR checks
while the oracle remains an opt-in, comparatively expensive parser gate.

## Real-source compatibility report

`tools/parser-corpus-report/run` measures parser coverage over the pinned
Scala 3.9.0 checkout. It discovers `library/src` and `compiler/src`, submits
the Scala files as one batch, and parses each file in an isolated Rust worker
process with a timeout. The runner writes a deterministic JSON report:

```text
tools/parser-corpus-report/run /path/to/scala3-3.9.0 \
  --output /tmp/parser-corpus-3.9.0.json
```

The report separates clean files, files with recoverable diagnostics, scanner
failures, panics, and hangs. It also aggregates stable parser issue-code
histograms and first-failure buckets with representative paths. The initial
baseline is checked in at
`tools/parser-corpus-report/baseline-scala3-3.9.0.json`, generated from Scala
3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`. The baseline is a
measurement of the current parser, not a claim that the full Scala grammar is
implemented; its highest-frequency buckets are backlog input for later parser
issues. The post-#186–#193 Parser v0.1 measurement is recorded in
`tools/parser-corpus-report/parser-v0.1-final-scala3-3.9.0.json`; it attempted
1,236 files, parsed 389 without diagnostics (31.47%), and had zero hard
failures, panics, or hangs. The comparison, remaining syntax dispositions,
and evidence-based exit criteria are documented in
[`parser-v0.1-compatibility.md`](parser-v0.1-compatibility.md).
An earlier rerun after PR #308 is recorded in
`tools/parser-corpus-report/parser-post-issue-308-scala3-3.9.0.json`: 600 of
1,236 files parse without diagnostics (48.54%), with zero hard failures,
panics, or hangs.

The latest rerun, after PR #503, is recorded in
`tools/parser-corpus-report/parser-post-issue-506-scala3-3.9.0.json`: 1,127 of
1,236 files parse without diagnostics (91.18%), with zero hard failures,
panics, or hangs. See
[`parser-v0.1-compatibility.md`](parser-v0.1-compatibility.md) for the
comparison and failure-bucket analysis.

## Extension rule

Each grammar increment should add the smallest AST construction and focused
unit tests at the lowest affected layer, extend the oracle fixtures when the
construct is supported, and finish with its own commit. Keep raw token access,
source spans, diagnostics, recovery, context, and ownership in these stable
infrastructure layers so later grammar work remains ordinary recursive descent.

## Parsing files on separate threads

A caller can run `DetachedParse::parse(source, id, tokens, features)` per file.
Each invocation owns its interner and uses the same parser and scanner feedback
as the direct entry point. Once workers return, consume each result with
`into_session(&mut store.names)` in stable input order. This produces the
ordinary `ParseResult` that the namer accepts. Binding visits every allocated
node, including recovery nodes, and translates name-bearing diagnostics. It
preserves tree IDs and namespaces. The compiler chooses the worker count,
error policy and order of naming. Naming and typing still require exclusive
access to the semantic store.

The standalone client measures lexical scanning and parsing on 64 files with
64 integer methods each, reusing package, parameter and method spellings.
Elapsed times below are local medians of five release-mode runs on Rust 1.98.1.
The total is measured per sample before taking its median.

| Mode | Scan and parse (ms) | Bind names (ms) | Total (ms) |
| --- | ---: | ---: | ---: |
| Direct, sequential | 18.81 | included | 18.81 |
| Detached, one worker | 23.16 | 1.51 | 24.64 |
| Detached, four workers | 10.58 | 1.72 | 12.37 |

The detached path adds a private interner per file and keeps the worker outputs
alive until binding. The measurement excludes naming, typing and code generation.
To repeat it from the repository root, run

```sh
cargo test --release --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --target-dir target --locked measure_parallel_parse -- --ignored --nocapture
```

A local differential run compared every allocated node, root, feature set,
and diagnostic with the direct parser, using identically prepopulated session
interners and sorted input paths. The pinned Scala checkout
(`777528f19a58e794c9954a42f433373472ec57f8`, `compiler/src` and `library/src`)
matched on 1,236 files and 1,248,124 nodes. The 1,441 Scala files tracked by
this repository matched on 49,819 nodes and 1,129 parser diagnostics.


## Cooperative worker cancellation

`DetachedParse::parse_controlled` adds an operational result separate from syntax
diagnostics. It owns a private interner and drops the tree/reports/names on
interruption. A private token adapter polls around advancement, winds grammar
through EOF at the last consumed real-token boundary, and withholds that result.
It preserves scanner feedback and source progress contracts without depending
on a concrete lexer. Lookahead/feedback and finish helpers are not preempted.
Successful ASTs, typed issues and syntax-site metadata match the ordinary path.
See [source parsing cancellation](source-parsing-cancellation.md) for phase
boundaries, retry obligations, corpus evidence and timing scope.
