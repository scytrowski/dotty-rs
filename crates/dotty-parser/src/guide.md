## Parse with a concrete token source

This example uses `dotty-lexer` alongside `dotty-parser` and `dotty-core`.
The lexer is only a test dependency of this crate; consumers choose their own
implementation of [`dotty_core::TokenSource`].

```rust
use dotty_core::{NameInterner, SourceId, SourceText, TreeKind};
use dotty_lexer::ContextualScanner;
use dotty_parser::Parser;

let text = "class Answer { def value: Int = 42 }";
let mut names = NameInterner::new();
let mut scanner = ContextualScanner::new(text)?;
let lexer_diagnostics = scanner.take_diagnostics();
let parser = Parser::new(
    SourceText::new(text)?, SourceId::from_index(0), scanner, &mut names,
);
let result = parser.source_compilation_unit();
assert!(result.diagnostics.is_empty());
assert!(matches!(result.ast.get(result.root).kind, TreeKind::PackageDef(_)));
assert!(lexer_diagnostics.is_empty());
# Ok::<(), Box<dyn std::error::Error>>(())
```

Successful parsing can return recovered trees and parser diagnostics. Lexer
diagnostics remain on the token source and must also be handled. Neither an
empty diagnostic list nor a structurally valid AST proves that naming, typing,
or code generation supports the program.

For parallel parsing, [`DetachedParse`] owns local names until binding into a
session interner. Bind sources in stable input order and retain their source
identity. Keep parser features and effective language-import policy with the
parse result when reproducing dialect-dependent behavior.

[`DetachedParse::into_session_controlled`] checks while interning spellings and
remapping arena nodes and parser diagnostics. Interruption drops that parse;
already interned spellings remain valid in the session. Reparse to retry with
a fresh control. Each remapping helper completes between checks, and binding
still runs in caller-selected input order.


For navigation, `ParseResult::member_names` exposes half-open UTF-8 name
tokens for bare expression identifiers, explicit selections and simple value
declarations, including explicit constructor accessors. A bare identifier
or selector on the left of a direct assignment identifies its assignment tree.
[`SourceMemberNames::term_names`] visits both expression forms in token order. Resolve field identity against
the committed typed bindings for the same parse.

Use [`SourceMemberNames::parameter_name`] with a named method parameter or plain constructor
parameter declaration tree to obtain its exact name, including any backticks.

Use [`SourceMemberNames::type_parameter_name`] with the original class or method
`TypeDef` to locate a type parameter name. The token includes backticks but
excludes variance markers, annotations and comments. Wildcard or recovered
missing names have no token; this metadata does not resolve a type parameter.

Use [`SourceMemberNames::class_name`] on an ordinary class declaration and
[`SourceMemberNames::parent_name`] on a template parent to locate the names in
`class Child(start: Int) extends Base(start)`. The parent token covers only `Base`.

[`SourceMemberNames::constructions`] lists the written type name and application tree
of each simple explicit `new` in token order, including nested allocations.

[`ParseResult::call_names`] retains the method token through a leading explicit
type application: `o.id[Int](42)` records `id`, excluding the brackets. Only the
first value application contributes that token; subsequent clauses have their
own argument-list ranges. These syntax records do not resolve a method.

A cursor between the parentheses of a completed call selects the innermost
argument list. The returned index follows written argument order.

```rust
use dotty_core::{NameInterner, SourceId, SourceText};
use dotty_lexer::ContextualScanner;
use dotty_parser::parse_expression_fragment;

let text = "outer(inner(1, 2), 3)";
let parsed = parse_expression_fragment(SourceText::new(text)?, SourceId::from_index(0),
    ContextualScanner::new(text)?, &mut NameInterner::new());
let cursor = text.find(", 2").unwrap() as u32 + 1;
let inner = parsed.call_arguments.at(cursor).unwrap();
assert_eq!(inner.argument_index(cursor), Some(1));
assert_eq!(inner.range.start(), text.find("(1").unwrap() as u32);

let text = "ops.pick(1, true, ";
let parsed = parse_expression_fragment(SourceText::new(text)?, SourceId::from_index(0),
    ContextualScanner::new(text)?, &mut NameInterner::new());
let cursor = text.len() as u32;
let open = parsed.call_arguments.unfinished_at(cursor).unwrap();
assert_eq!(open.slot_at(cursor), Some(2));
assert_eq!(open.arguments.len(), 2);
# Ok::<(), Box<dyn std::error::Error>>(())
```


Unfinished lists retain diagnostic provenance in
[`CallArgumentList::recovery_diagnostics`]. These are indices in the original
parser diagnostic list. [`SourceCallArguments::recovery_owner`] identifies the
application even when recovery reports the following declaration's token.
This does not certify that a recovered declaration is safe to type. Unrelated
syntax errors and missing enclosing class closers remain unattributed. Preserve
the original parse and diagnostic ordering; taking diagnostics from a driver
clears existing provenance indices.

`ParseResult::member_names` also retains exact tokens for ordinary identifier
and dotted type-reference paths. `SourceMemberNames::type_name` takes a tree
from that same parse and excludes qualifiers, comments and applied arguments
from a selector's name. Qualifier segments have their own tokens. These ranges
supply syntax evidence; semantic resolution remains a later operation. Synthetic
nodes, `#` projection selectors and `this`/`super` paths have no entry here.

```rust
use dotty_core::{NameInterner, SourceId, SourceText, TreeKind};
use dotty_lexer::ContextualScanner;
use dotty_parser::parse_compilation_unit;

let text = "class Use(value: model./* note */`Item`)";
let parsed = parse_compilation_unit(SourceText::new(text)?, SourceId::from_index(7),
    ContextualScanner::new(text)?, &mut NameInterner::new());
assert!(parsed.diagnostics.is_empty());
let (tree, _) = parsed.ast.iter().find(|(_, n)| matches!(n.kind, TreeKind::Select(_)))
    .ok_or("expected the selected type")?;
let token = parsed.member_names.type_name(tree).ok_or("expected a written name")?;
assert_eq!(&text[token.start() as usize..token.end() as usize], "`Item`");
# Ok::<(), Box<dyn std::error::Error>>(())
```


## Discard an interrupted worker parse

[`DetachedParse::parse_controlled`] uses local names and the shared control and
`TokenSource` contracts. It checks at entry, around token advancement and before
returning. Interruption discards the entire temporary tree, diagnostics and
interner; a session receives names only after a completed result is bound.
The private EOF used to unwind grammar preserves the consumed-token boundary
and never becomes a published parse result. Ordinary entry points are unchanged.

```rust
use dotty_core::{AnalysisCancelled, CancellationToken, SourceId, SourceText};
use dotty_lexer::ContextualScanner;
use dotty_parser::DetachedParse;
let text = "class C { def value(): Int = 40 }";
let token = CancellationToken::new();
token.cancel();
let result = DetachedParse::parse_controlled(SourceText::new(text)?,
    SourceId::from_index(7), ContextualScanner::new(text)?, Default::default(), &token);
assert!(matches!(result, Err(AnalysisCancelled)));
# Ok::<(), Box<dyn std::error::Error>>(())
```

Construct a token stream with its own controlled API to interrupt scanning too.
A token-source lookahead/feedback operation, final syntax sorting or later name
binding runs to completion before another checkpoint. This is cooperative
control, with no stable poll count or wall-clock deadline. Retry with original
text/tokens and a fresh control; bind completed files in stable input order.
