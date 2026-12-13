use crossbeam_channel::{Receiver, Sender, select, unbounded};
use dotty::core::{DiagnosticSeverity, DocumentText, PositionEncoding, TextRange};
use dotty::{SourceDiagnostic, SourceSignatureParameter, SourceSymbolInfo, SourceSymbolSignature};
use dotty_lsp::analysis::{
    Analysis, Document, Documents, Problem, analyze_with_classpath_controlled,
};
use lsp_server::{Connection, Message, Notification, Request, Response};
use serde_json::{Value, json};
use std::{error::Error, sync::Arc, thread};

type Job = (u64, Documents, Arc<dyn dotty::AnalysisControl>);
type Completed = (u64, Analysis);

fn wire_range(text: &DocumentText, r: TextRange, enc: PositionEncoding) -> Option<Value> {
    let (sl, sc) = text.position(r.start(), enc)?;
    let (el, ec) = text.position(r.end(), enc)?;
    Some(json!({"start":{"line":sl,"character":sc},"end":{"line":el,"character":ec}}))
}
fn type_label(ty: &dotty::SourceType) -> String {
    use dotty::SourceTypeKind;
    match &ty.kind {
        SourceTypeKind::Named(named) => named.name.to_string(),
        SourceTypeKind::Literal(value) => literal_label(value),
        SourceTypeKind::Parameter { name, .. } | SourceTypeKind::TypeParameter { name, .. } => {
            name.to_string()
        }
        SourceTypeKind::Applied {
            constructor,
            arguments,
        } => {
            let arguments: Vec<_> = arguments.iter().map(type_label).collect();
            format!("{}[{}]", type_label(constructor), arguments.join(", "))
        }
        SourceTypeKind::ByName { result } => format!("=> {}", type_label(result)),
        SourceTypeKind::Repeated { element } => format!("{}*", type_label(element)),
        SourceTypeKind::Union { left, right } => {
            format!("({} | {})", type_label(left), type_label(right))
        }
        SourceTypeKind::Intersection { left, right } => {
            format!("({} & {})", type_label(left), type_label(right))
        }
    }
}

// Literal labels are a presentation choice of this protocol fixture. The
// library retains decoded payloads and floating bits, not source spelling.
fn literal_label(value: &dotty::SourceLiteral) -> String {
    use dotty::SourceLiteral;
    fn quoted(units: impl IntoIterator<Item = u16>, quote: char) -> String {
        let mut result = String::from(quote);
        for unit in units {
            match unit {
                0x09 => result.push_str("\\t"),
                0x0A => result.push_str("\\n"),
                0x0D => result.push_str("\\r"),
                0x5C => result.push_str("\\\\"),
                unit if u32::from(unit) == u32::from(quote) => {
                    result.push('\\');
                    result.push(quote);
                }
                0..=0x1F | 0x7F | 0xD800..=0xDFFF => result.push_str(&format!("\\u{unit:04X}")),
                unit => result.push(char::from_u32(u32::from(unit)).unwrap()),
            }
        }
        result.push(quote);
        result
    }
    fn floating(value: impl std::fmt::Display, suffix: &str) -> String {
        let mut text = value.to_string();
        if !text.contains(['.', 'e', 'E']) {
            text.push_str(".0");
        }
        format!("{text}{suffix}")
    }
    match value {
        SourceLiteral::Boolean(value) => value.to_string(),
        SourceLiteral::Char(unit) => quoted([*unit], '\''),
        SourceLiteral::Int(value) => value.to_string(),
        SourceLiteral::Long(value) => format!("{value}L"),
        SourceLiteral::FloatBits(bits) if f32::from_bits(*bits).is_finite() => {
            floating(f32::from_bits(*bits), "f")
        }
        SourceLiteral::DoubleBits(bits) if f64::from_bits(*bits).is_finite() => {
            floating(f64::from_bits(*bits), "")
        }
        SourceLiteral::FloatBits(bits) => format!("FloatBits(0x{bits:08X})"),
        SourceLiteral::DoubleBits(bits) => format!("DoubleBits(0x{bits:016X})"),
        SourceLiteral::String(text) => quoted(text.encode_utf16(), '"'),
    }
}

// Use owned evidence only when the client can present both sides. Projection
// errors keep the existing fallback; no old TypeId is read from a newer arena.
fn retained_mismatch_message(types: &dotty::TypeMismatchTypes) -> Option<String> {
    let actual = types.actual.as_ref().ok()?;
    let expected = types.expected.as_ref().ok()?;
    fn has_literal(ty: &dotty::SourceType) -> bool {
        use dotty::SourceTypeKind as K;
        match &ty.kind {
            K::Literal(_) => true,
            K::Applied {
                constructor,
                arguments,
            } => has_literal(constructor) || arguments.iter().any(has_literal),
            K::Union { left, right } | K::Intersection { left, right } => {
                has_literal(left) || has_literal(right)
            }
            K::ByName { result } => has_literal(result),
            K::Repeated { element } => has_literal(element),
            _ => false,
        }
    }
    if !has_literal(actual) && !has_literal(expected) {
        return None;
    }
    comparison_message(types)
}

fn comparison_message(types: &dotty::TypeMismatchTypes) -> Option<String> {
    let actual = types.actual.as_ref().ok()?;
    let expected = types.expected.as_ref().ok()?;
    Some(format!(
        "Expected {}, found {}",
        type_label(expected),
        type_label(actual)
    ))
}

fn indecisive_message(types: &dotty::TypeComparisonTypes) -> Option<String> {
    let actual = types.actual.as_ref().ok()?;
    let expected = types.expected.as_ref().ok()?;
    Some(format!(
        "Cannot check whether {} conforms to {}",
        type_label(actual),
        type_label(expected)
    ))
}

fn parameter_labels(parameters: &[SourceSignatureParameter]) -> Vec<String> {
    parameters
        .iter()
        .map(|p| {
            let default = if p.default_getter.is_some() {
                " = …"
            } else {
                ""
            };
            let repeated = if p.varargs { "*" } else { "" };
            format!("{}: {}{repeated}{default}", p.name, type_label(&p.ty))
        })
        .collect()
}

fn clause_labels(clauses: &[dotty::SourceSignatureClause]) -> String {
    clauses
        .iter()
        .map(|clause| {
            let mode = match clause.kind {
                dotty::core::MethodKind::Plain => "",
                dotty::core::MethodKind::Implicit => "implicit ",
                dotty::core::MethodKind::Contextual => "using ",
            };
            format!(
                "({mode}{})",
                parameter_labels(&clause.parameters).join(", ")
            )
        })
        .collect()
}

fn instantiated_name(name: &str, view: &dotty::ResolvedCallInstantiation) -> String {
    let arguments: Vec<_> = view.type_arguments.iter().map(type_label).collect();
    format!("{name}[{}]", arguments.join(", "))
}

fn checked_signature_information(call: &dotty::ResolvedCallSignature<'_>) -> Value {
    full_signature_information(
        &call.instantiation.map_or_else(
            || call.name.to_owned(),
            |view| instantiated_name(call.name, view),
        ),
        call.clauses,
        call.result,
        call.active_parameter,
    )
}

fn provisional_signature_information(call: &dotty::ActiveCallSignature<'_>) -> Value {
    let name = if call.type_arguments.is_empty() {
        call.name.to_string()
    } else {
        let arguments: Vec<_> = call.type_arguments.iter().map(type_label).collect();
        format!("{}[{}]", call.name, arguments.join(", "))
    };
    full_signature_information(&name, &call.clauses, &call.result, call.active_parameter)
}

fn full_signature_information(
    name: &str,
    clauses: &[dotty::SourceSignatureClause],
    result: &dotty::SourceType,
    active_parameter: Option<usize>,
) -> Value {
    // LSP 3.17 defaults an absent activeParameter to zero when parameters exist.
    // Keep the full label, but avoid highlighting a later clause inside `()`.
    let labels = if active_parameter.is_some() {
        clauses
            .iter()
            .flat_map(|clause| parameter_labels(&clause.parameters))
            .collect()
    } else {
        Vec::new()
    };
    let label = format!(
        "def {}{}: {}",
        name,
        clause_labels(clauses),
        type_label(result)
    );
    labelled_signature(label, labels)
}

fn constructor_information(
    usage: dotty::SourceConstructorUse,
    instance: &dotty::SourceType,
    parameters: &[SourceSignatureParameter],
    declarations: &[dotty::SourceConstructorParameter],
) -> Value {
    use dotty::ConstructorParameterKind::{Plain, Val, Var};
    let labels: Vec<_> = parameters
        .iter()
        .zip(declarations)
        .map(|(p, decl)| {
            let prefix = match decl.kind {
                Plain => "",
                Val => "val ",
                Var => "var ",
            };
            format!("{prefix}{}: {}", p.name, type_label(&p.ty))
        })
        .collect();
    let prefix = match usage {
        dotty::SourceConstructorUse::Allocation => "new",
        dotty::SourceConstructorUse::DirectParent { .. } => "extends",
    };
    let label = format!("{prefix} {}({})", type_label(instance), labels.join(", "));
    labelled_signature(label, labels)
}

fn labelled_signature(label: String, labels: Vec<String>) -> Value {
    let parameters: Vec<_> = labels
        .into_iter()
        .map(|label| json!({"label":label}))
        .collect();
    json!({"label":label,"parameters":parameters})
}

fn signature_help(selected: Value, active_parameter: Option<usize>) -> Value {
    let mut help = json!({"signatures":[selected],"activeSignature":0});
    if let Some(index) = active_parameter {
        help["activeParameter"] = json!(index);
    }
    help
}

fn hover_label(info: &SourceSymbolInfo) -> String {
    let name = &info.name;
    match &info.signature {
        SourceSymbolSignature::Class => format!("class {name}"),
        SourceSymbolSignature::Value(ty) => format!("{name}: {}", type_label(ty)),
        SourceSymbolSignature::Method {
            type_parameters,
            clauses,
            result,
            ..
        } => {
            let name = if type_parameters.is_empty() {
                name.to_string()
            } else {
                let parameters: Vec<_> = type_parameters
                    .iter()
                    .map(|p| {
                        let variance = match p.declared_variance {
                            Some(dotty::core::Variance::Covariant) => "+",
                            Some(dotty::core::Variance::Contravariant) => "-",
                            _ => "",
                        };
                        format!(
                            "{variance}{} >: {} <: {}",
                            p.name,
                            type_label(&p.low),
                            type_label(&p.high)
                        )
                    })
                    .collect();
                format!("{name}[{}]", parameters.join(", "))
            };
            format!(
                "def {name}{}: {}",
                clause_labels(clauses),
                type_label(result)
            )
        }
    }
}

fn offset(text: &DocumentText, p: &Value, enc: PositionEncoding) -> Option<u32> {
    text.offset(
        p["line"].as_u64()?.try_into().ok()?,
        p["character"].as_u64()?.try_into().ok()?,
        enc,
    )
}
fn apply_changes(
    doc: &Document,
    changes: &[Value],
    enc: PositionEncoding,
) -> Option<Arc<DocumentText>> {
    let mut current = doc.text.clone();
    for change in changes {
        let input = change["text"].as_str()?;
        let text = if let Some(range) = change.get("range") {
            let start = offset(&current, &range["start"], enc)? as usize;
            let end = offset(&current, &range["end"], enc)? as usize;
            if start > end {
                return None;
            }
            let mut s = current.as_str().to_owned();
            s.replace_range(start..end, input);
            s
        } else {
            input.to_owned()
        };
        current = Arc::new(DocumentText::new(text).ok()?);
    }
    Some(current)
}

#[derive(Default)]
struct Workspace {
    docs: Documents,
    revision: u64,
    active_control: Option<Arc<dotty::CancellationToken>>,
    ready: Option<Analysis>,
    related_information: bool,
}

impl Workspace {
    fn changed(&mut self, method: &str, p: &Value, enc: PositionEncoding) -> bool {
        let td = &p["textDocument"];
        let Some(uri) = td["uri"].as_str() else {
            return false;
        };
        if method == "textDocument/didClose" {
            if self.docs.remove(uri).is_none() {
                return false;
            }
        } else {
            let Some(version) = td["version"].as_i64().and_then(|n| i32::try_from(n).ok()) else {
                return false;
            };
            let text = match method {
                "textDocument/didOpen" => {
                    if self.docs.contains_key(uri) {
                        return false;
                    }
                    let Some(t) = td["text"]
                        .as_str()
                        .and_then(|t| DocumentText::new(t.to_owned()).ok())
                    else {
                        return false;
                    };
                    Arc::new(t)
                }
                "textDocument/didChange" => {
                    let Some(d) = self.docs.get(uri) else {
                        return false;
                    };
                    if version <= d.version {
                        return false;
                    }
                    let Some(t) = p["contentChanges"]
                        .as_array()
                        .and_then(|changes| apply_changes(d, changes, enc))
                    else {
                        return false;
                    };
                    t
                }
                _ => return false,
            };
            self.docs.insert(uri.to_owned(), Document { version, text });
        }
        if let Some(control) = self.active_control.take() {
            control.cancel();
        }
        self.revision += 1;
        self.ready = None;
        true
    }

    fn job(&mut self) -> Job {
        let token = Arc::new(dotty::CancellationToken::new());
        self.active_control = Some(token.clone());
        (self.revision, self.docs.clone(), token)
    }

    // A change in any open document can redirect a call in any other file.
    fn accept(&mut self, (revision, result): Completed) -> bool {
        if revision != self.revision {
            return false;
        }
        self.ready = Some(result);
        true
    }

    fn navigation(
        &self,
        method: &str,
        p: &Value,
        enc: PositionEncoding,
        links: bool,
    ) -> Option<Value> {
        let uri = p["textDocument"]["uri"].as_str()?;
        let text = &self.docs.get(uri)?.text;
        let pos = offset(text, &p["position"], enc)?;
        let analysis = self.ready.as_ref()?;
        let source = analysis.source(uri)?;
        if method == "textDocument/signatureHelp" {
            if let Some(call) = analysis.members.call_signature_at(source, pos) {
                return Some(signature_help(
                    checked_signature_information(&call),
                    call.active_parameter.map(|parameter| {
                        call.clauses[..call.active_clause]
                            .iter()
                            .map(|clause| clause.parameters.len())
                            .sum::<usize>()
                            + parameter
                    }),
                ));
            }
            if let Some(ctor) = analysis
                .members
                .primary_constructor_signature_at(source, pos)
            {
                return Some(signature_help(
                    constructor_information(
                        ctor.construction.usage,
                        ctor.instance,
                        ctor.parameters,
                        ctor.declarations,
                    ),
                    ctor.active_parameter,
                ));
            }
            if let Some(ctor) = analysis.unfinished.primary_constructor_at(source, pos) {
                let info = constructor_information(
                    ctor.usage,
                    ctor.instance,
                    ctor.parameters,
                    ctor.declarations,
                );
                return Some(json!({"signatures":[info],"activeParameter":ctor.active_parameter}));
            }
            let pending = analysis.unfinished.at(source, pos)?;
            let flat = |c: &dotty::ActiveCallSignature<'_>| {
                c.active_parameter.map(|p| {
                    c.clauses[..c.active_clause]
                        .iter()
                        .map(|clause| clause.parameters.len())
                        .sum::<usize>()
                        + p
                })
            };
            let first = flat(pending.candidates.first()?);
            let shared = pending.candidates.iter().all(|c| flat(c) == first);
            let signatures: Vec<_> = pending
                .candidates
                .iter()
                .map(|c| {
                    let mut signature = provisional_signature_information(c);
                    if !shared && let Some(parameter) = flat(c) {
                        signature["activeParameter"] = json!(parameter);
                    }
                    signature
                })
                .collect();
            let mut help = json!({"signatures":signatures});
            if shared && let Some(parameter) = first {
                help["activeParameter"] = json!(parameter);
            }
            return Some(help);
        }
        if method == "textDocument/hover" {
            if let Some(parameter) = analysis.members.type_parameter_at(source, pos) {
                let token = analysis
                    .members
                    .type_reference_at(source, pos)
                    .map_or(parameter.target.name, |r| r.origin.span().range());
                let label = format!(
                    "type {} >: {} <: {}",
                    parameter.name,
                    type_label(&parameter.low),
                    type_label(&parameter.high)
                );
                return Some(
                    json!({"contents":{"kind":"plaintext","value":label},"range":wire_range(text,token,enc)?}),
                );
            }
            if let Some(reference) = analysis.members.type_reference_at(source, pos) {
                let label = if reference.target.is_some()
                    && reference.kind == dotty::core::SymbolKind::Class
                {
                    format!("class {}", type_label(&reference.ty))
                } else {
                    type_label(&reference.ty)
                };
                return Some(
                    json!({"contents":{"kind":"plaintext","value":label},"range":wire_range(text,reference.origin.span().range(),enc)?}),
                );
            }
            let (site, info) = analysis.members.symbol_info_at(source, pos)?;
            let info = analysis
                .members
                .member_type_at(source, pos)
                .map_or(info, |view| &view.info);
            let token = site
                .usage
                .map_or(site.target.name, |usage| usage.span().range());
            let label = analysis
                .members
                .call_instantiation_at(source, pos)
                .map_or_else(
                    || hover_label(info),
                    |view| {
                        format!(
                            "def {}{}: {}",
                            instantiated_name(&info.name, view),
                            clause_labels(&view.clauses),
                            type_label(&view.result)
                        )
                    },
                );
            return Some(json!({"contents":{"kind":"plaintext","value":label},
                "range":wire_range(text, token, enc)?}));
        }
        if method == "textDocument/references" {
            let (symbol, target) = analysis
                .members
                .symbol_at(source, pos)
                .map(|site| (site.symbol, Some(site.target)))
                .or_else(|| {
                    analysis
                        .members
                        .type_reference_at(source, pos)
                        .map(|r| (r.symbol, r.target))
                })?;
            let location = |file, range| {
                let uri = analysis.uri(file)?;
                Some(json!({"uri":uri, "range":wire_range(&self.docs.get(uri)?.text, range, enc)?}))
            };
            let mut locations = Vec::new();
            if p["context"]["includeDeclaration"].as_bool()?
                && let Some(target) = target
            {
                locations.push(location(target.source, target.name)?);
            }
            for reference in analysis.members.references_to(symbol) {
                locations.push(location(reference.source(), reference.span().range())?);
            }
            return Some(Value::Array(locations));
        }
        let site = analysis.members.symbol_at(source, pos)?;
        let target = site.target;
        let origin = site.usage?;
        let target_uri = analysis.uri(target.source)?;
        let target_text = &self.docs.get(target_uri)?.text;
        let name = wire_range(target_text, target.name, enc)?;
        if links {
            Some(
                json!([{"originSelectionRange":wire_range(text,origin.span().range(),enc)?,
                "targetUri":target_uri,"targetRange":wire_range(target_text,target.declaration,enc)?,"targetSelectionRange":name}]),
            )
        } else {
            Some(json!({"uri":target_uri,"range":name}))
        }
    }

    fn related_overloads(
        &self,
        files: &Analysis,
        problem: &Problem,
        enc: PositionEncoding,
    ) -> Vec<Value> {
        let Problem::Semantic(dotty::SemanticDiagnostic {
            issue: dotty::SemanticIssue::Typing(error),
            ..
        }) = problem
        else {
            return Vec::new();
        };
        let mut related = Vec::new();
        let mut add = |source, range, message: &str| {
            let uri = files.uri(source)?;
            let range = wire_range(&self.docs.get(uri)?.text, range, enc)?;
            related.push(json!({"location":{"uri":uri,"range":range},"message":message}));
            Some(())
        };
        for c in error.overload_candidates() {
            use dotty::typer::{NamedArgumentRejection as N, OverloadRejection as R};
            let message = match c.reason {
                Some(R::ArgumentNonConformance {
                    actual_description,
                    expected_description,
                    types,
                    ..
                }) => retained_mismatch_message(types).unwrap_or_else(|| {
                    format!("Expected {expected_description}, found {actual_description}")
                }),
                Some(R::NamedArgument {
                    reason: N::Unknown(_),
                    ..
                }) => format!(
                    "Unknown parameter {}",
                    c.argument
                        .and_then(|a| a.label.as_deref())
                        .unwrap_or("name")
                ),
                Some(R::NamedArgument {
                    reason: N::Duplicate(_),
                    ..
                }) => "Parameter supplied twice".into(),
                Some(R::NamedArgument {
                    reason: N::MisplacedPositional,
                    ..
                }) => "Misplaced positional argument".into(),
                Some(R::WrongArity { expected, actual }) => {
                    format!("Expected {expected} arguments, found {actual}")
                }
                Some(R::MissingRequiredArgument { .. }) => {
                    "Required parameter has no argument".into()
                }
                None => "Applicable overload".into(),
                _ => "Rejected overload".into(),
            };
            if let Some(arg) = c.argument {
                add(arg.location.source(), arg.location.span().range(), &message);
            }
            if let Some(target) = c.target {
                let site = target.parameter.map_or(target.method, |p| p.target);
                add(site.source, site.name, &message);
            }
        }
        related
    }

    fn publish(&self, conn: &Connection, enc: PositionEncoding) -> Result<(), Box<dyn Error>> {
        if let Some(files) = &self.ready {
            for (uri, file) in &files.files {
                let doc = &self.docs[uri];
                let mut diagnostics = Vec::new();
                for problem in &file.problems {
                    let report = match problem {
                        Problem::Semantic(diagnostic) => &render_semantic(diagnostic),
                        Problem::Preparation(d) => &d.render(),
                        Problem::Sources(error) => &unlocated_error(error),
                        Problem::Scan(error) => &unlocated_error(error),
                        Problem::Cycle { cycle, location } => &SourceDiagnostic {
                            code: Some(cycle.code()),
                            location: *location,
                            severity: DiagnosticSeverity::Error,
                            message: match cycle.phase() {
                                dotty::SignaturePhase::Headers => "Cyclic class header dependency",
                                dotty::SignaturePhase::Members => {
                                    "Cyclic member signature dependency"
                                }
                            }
                            .into(),
                        },
                        Problem::Pending { name, location, .. } => &SourceDiagnostic {
                            code: None,
                            location: *location,
                            severity: DiagnosticSeverity::Error,
                            message: format!("Waiting for the signature of '{name}'"),
                        },
                    };
                    let related = if self.related_information {
                        self.related_overloads(files, problem, enc)
                    } else {
                        Vec::new()
                    };
                    publish_problem(conn, uri, &doc.text, enc, report, related, &mut diagnostics)?;
                }
                notify(conn, uri, Some(doc.version), diagnostics)?;
            }
        }
        Ok(())
    }
}

fn render_semantic(report: &dotty::SemanticDiagnostic) -> SourceDiagnostic {
    match &report.issue {
        dotty::SemanticIssue::Typing(error) => {
            use dotty::typer::TyperError;
            if matches!(
                error.error(),
                TyperError::ApplicationArgumentConformanceUnsupported { .. }
                    | TyperError::ExpectedExpressionConformanceUnsupported { .. }
                    | TyperError::IfConditionConformanceUnsupported { .. }
                    | TyperError::WhileConditionConformanceUnsupported { .. }
                    | TyperError::ReturnExpressionConformanceUnsupported { .. }
                    | TyperError::LocalValueConformanceUnsupported { .. }
            ) {
                return SourceDiagnostic {
                    code: error.code(),
                    location: error.location(),
                    severity: DiagnosticSeverity::Error,
                    message: error
                        .compared_types()
                        .and_then(indecisive_message)
                        .unwrap_or_else(|| "Cannot check this type comparison".into()),
                };
            }
            let comparison = error
                .mismatched_types()
                .and_then(|types| match error.error() {
                    TyperError::IfConditionTypeMismatch { .. }
                    | TyperError::WhileConditionTypeMismatch { .. }
                    | TyperError::ReturnExpressionTypeMismatch { .. }
                    | TyperError::LocalValueTypeMismatch { .. } => comparison_message(types),
                    _ => retained_mismatch_message(types),
                });
            if let Some(message) = comparison {
                return SourceDiagnostic {
                    code: error.code(),
                    location: error.location(),
                    severity: DiagnosticSeverity::Error,
                    message,
                };
            }
            let message = match error.error() {
                TyperError::AssignmentTargetImmutable { .. } => {
                    "Cannot assign to an immutable value"
                }
                TyperError::DuplicateNamedArgument { .. } => "Parameter supplied twice",
                TyperError::ExplicitTypeArgumentBoundViolation { .. }
                | TyperError::ConstructorTypeArgumentBoundViolation { .. } => {
                    "Type argument violates its declared bound"
                }
                TyperError::ConstructorTypeArgumentArityMismatch {
                    expected, actual, ..
                } => {
                    return SourceDiagnostic {
                        code: error.code(),
                        location: error.location(),
                        severity: DiagnosticSeverity::Error,
                        message: format!(
                            "Expected {expected} constructor type {}, got {actual}",
                            if *expected == 1 {
                                "argument"
                            } else {
                                "arguments"
                            }
                        ),
                    };
                }
                TyperError::OverloadApplicationNoApplicable { .. } => {
                    "No overload accepts these arguments"
                }
                TyperError::AmbiguousOverloadApplication { .. } => {
                    "More than one overload accepts these arguments"
                }
                _ => return error.render(),
            };
            SourceDiagnostic {
                code: error.code(),
                location: error.location(),
                severity: DiagnosticSeverity::Error,
                message: message.into(),
            }
        }
        dotty::SemanticIssue::Warning { source, diagnostic } => {
            SourceDiagnostic::from_typer_warning(*source, diagnostic)
        }
        dotty::SemanticIssue::InvalidClass(id)
            if report.phase == dotty::SemanticPhase::ClassBody =>
        {
            unlocated_error(&dotty::ClassBodyError::InvalidClass(*id))
        }
        dotty::SemanticIssue::InvalidClass(id) => {
            unlocated_error(&dotty::ClassHeaderError::InvalidClass(*id))
        }
        dotty::SemanticIssue::BodyUnavailable(id) => SourceDiagnostic {
            code: None,
            severity: DiagnosticSeverity::Error,
            message: format!("Source body unavailable: {id:?}"),
            location: None,
        },
        dotty::SemanticIssue::InvalidMember(id) => {
            unlocated_error(&dotty::MemberSignatureError::InvalidMember(*id))
        }
    }
}

fn unlocated_error(error: &dyn Error) -> SourceDiagnostic {
    SourceDiagnostic {
        code: None,
        location: None,
        severity: DiagnosticSeverity::Error,
        message: error.to_string(),
    }
}

fn publish_problem(
    conn: &Connection,
    uri: &str,
    text: &DocumentText,
    enc: PositionEncoding,
    problem: &SourceDiagnostic,
    related: Vec<Value>,
    diagnostics: &mut Vec<Value>,
) -> Result<(), Box<dyn Error>> {
    let severity = match problem.severity {
        DiagnosticSeverity::Error => 1,
        DiagnosticSeverity::Warning => 2,
        DiagnosticSeverity::Note => 3,
    };
    if let Some(range) = problem
        .location
        .and_then(|s| wire_range(text, s.span().range(), enc))
    {
        let mut diagnostic = json!({
            "range": range, "severity": severity,
            "source": "dotty", "message": problem.message
        });
        if let Some(code) = problem.code {
            diagnostic["code"] = json!(code);
        }
        if !related.is_empty() {
            diagnostic["relatedInformation"] = Value::Array(related);
        }
        diagnostics.push(diagnostic);
    } else {
        // LSP document diagnostics require a range. Keep unlocated errors visible.
        let params = json!({"type": severity, "message": format!("{uri}: {}", problem.message)});
        conn.sender
            .send(Notification::new("window/logMessage".into(), params).into())?;
    }
    Ok(())
}

fn notify(
    conn: &Connection,
    uri: &str,
    version: Option<i32>,
    diagnostics: Vec<Value>,
) -> Result<(), Box<dyn Error>> {
    let mut p = json!({"uri":uri,"diagnostics":diagnostics});
    if let Some(v) = version {
        p["version"] = json!(v);
    }
    conn.sender
        .send(Notification::new("textDocument/publishDiagnostics".into(), p).into())?;
    Ok(())
}

fn worker(
    jobs: Receiver<Job>,
    done: Sender<Completed>,
    classpath: Option<dotty::classloader::CompositeClassPath>,
) {
    while let Ok((revision, docs, control)) = jobs.recv() {
        let Ok(result) = analyze_with_classpath_controlled(&docs, classpath.as_ref(), control)
        else {
            continue;
        };
        if done.send((revision, result)).is_err() {
            break;
        }
    }
}

fn serve(conn: &Connection) -> Result<(), Box<dyn Error>> {
    let (id, params) = conn.initialize_start()?;
    let enc = params
        .pointer("/capabilities/general/positionEncodings")
        .and_then(Value::as_array)
        .and_then(|choices| {
            choices.iter().find_map(|v| match v.as_str()? {
                "utf-8" => Some(PositionEncoding::Utf8),
                "utf-16" => Some(PositionEncoding::Utf16),
                _ => None,
            })
        })
        .unwrap_or(PositionEncoding::Utf16);
    let links = params
        .pointer("/capabilities/textDocument/definition/linkSupport")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let encoding = match enc {
        PositionEncoding::Utf16 => "utf-16",
        PositionEncoding::Utf8 => "utf-8",
    };
    let classpath = match params.pointer("/initializationOptions/classDirectory") {
        Some(value) => {
            use dotty::classloader::{CompositeClassPath, DirectoryClassPath, JmodClassPath};
            let classes = value
                .as_str()
                .ok_or("classDirectory must be a directory path")?;
            let jdk =
                std::env::var_os("JAVA_HOME").ok_or("set JAVA_HOME when using classDirectory")?;
            Some(CompositeClassPath::new(vec![
                Box::new(DirectoryClassPath::new(classes)),
                Box::new(JmodClassPath::new(
                    std::path::Path::new(&jdk).join("jmods/java.base.jmod"),
                )?),
            ]))
        }
        None => None,
    };
    conn.initialize_finish(
        id,
        json!({
            "capabilities": {
                "positionEncoding": encoding,
                "definitionProvider": true,
                "hoverProvider": true,
                "signatureHelpProvider": {"triggerCharacters": ["(", ","]},
                "referencesProvider": true,
                "textDocumentSync": {"openClose": true, "change": 2}
            }
        }),
    )?;
    let mut ws = Workspace {
        related_information: params
            .pointer("/capabilities/textDocument/publishDiagnostics/relatedInformation")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        ready: Some(Analysis::default()),
        ..Workspace::default()
    };
    let (send, jobs) = crossbeam_channel::bounded(1);
    let queued = jobs.clone();
    let (done, completed) = unbounded();
    let handle = thread::spawn(move || worker(jobs, done, classpath));
    let mut pending: Vec<Request> = Vec::new();
    enum Event {
        Input(Message),
        Completed(Box<Completed>),
    }
    loop {
        let event = select! {
            recv(completed) -> result => Event::Completed(Box::new(result?)),
            recv(conn.receiver) -> message => Event::Input(message?),
        };
        match event {
            Event::Completed(result) => {
                if ws.accept(*result) {
                    ws.publish(conn, enc)?;
                    for req in pending.drain(..) {
                        conn.sender.send(
                            Response::new_ok(
                                req.id,
                                ws.navigation(&req.method, &req.params, enc, links),
                            )
                            .into(),
                        )?;
                    }
                }
            }
            Event::Input(message) => match message {
                Message::Request(req) => {
                    if req.method == "shutdown"
                        && let Some(control) = &ws.active_control
                    {
                        control.cancel();
                    }
                    if conn.handle_shutdown(&req)? {
                        break;
                    }
                    if !matches!(
                        req.method.as_str(),
                        "textDocument/definition"
                            | "textDocument/references"
                            | "textDocument/hover"
                            | "textDocument/signatureHelp"
                    ) {
                        conn.sender.send(
                            Response::new_err(req.id, -32601, "Unsupported method".into()).into(),
                        )?;
                    } else if ws.ready.is_some() {
                        conn.sender.send(
                            Response::new_ok(
                                req.id,
                                ws.navigation(&req.method, &req.params, enc, links),
                            )
                            .into(),
                        )?;
                    } else {
                        pending.push(req);
                    }
                }
                Message::Notification(n) => {
                    if n.method == "exit" {
                        return Err("exit received without shutdown".into());
                    }
                    if n.method == "$/cancelRequest" {
                        if let Ok(id) =
                            serde_json::from_value::<lsp_server::RequestId>(n.params["id"].clone())
                            && let Some(i) = pending.iter().position(|r| r.id == id)
                        {
                            let r = pending.remove(i);
                            conn.sender.send(
                                Response::new_err(r.id, -32800, "Request cancelled".into()).into(),
                            )?;
                        }
                    } else if ws.changed(&n.method, &n.params, enc) {
                        for req in pending.drain(..) {
                            conn.sender.send(
                                Response::new_err(req.id, -32801, "Document changed".into()).into(),
                            )?;
                        }
                        if n.method == "textDocument/didClose"
                            && let Some(uri) = n.params["textDocument"]["uri"].as_str()
                        {
                            notify(conn, uri, None, vec![])?;
                        }
                        // Keep at most one waiting rebuild beside the one already running.
                        let _ = queued.try_recv();
                        send.send(ws.job())?;
                    }
                }
                Message::Response(_) => {}
            },
        }
    }
    drop(send);
    handle.join().map_err(|_| "analysis worker failed")?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let (connection, threads) = Connection::stdio();
    serve(&connection)?;
    drop(connection);
    threads.join()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dotty_lsp::analysis::FileResult;
    use std::collections::BTreeMap;

    #[test]
    fn unlocated_problem_is_logged_without_a_document_marker() {
        let uri = "file:///A.scala";
        let mut ws = Workspace::default();
        let enc = PositionEncoding::Utf16;
        let open = json!({"textDocument":{"uri":uri,"version":1,"text":"class A {}"}});
        assert!(ws.changed("textDocument/didOpen", &open, enc));
        let file = FileResult {
            problems: vec![Problem::Semantic(dotty::SemanticDiagnostic {
                phase: dotty::SemanticPhase::MemberSignature,
                class: None,
                owner_source: None,
                issue: dotty::SemanticIssue::Typing(Box::new(
                    dotty::ReportedTyperError::from_typer(
                        dotty::typer::TyperError::ApplicationArityMismatch {
                            source: dotty::core::SourceId::from_index(0),
                            tree_index: 0,
                            expected: 0,
                            actual: 1,
                        },
                        |_| None,
                    ),
                )),
            })],
        };
        let mut analysis = Analysis::default();
        analysis.files.insert(uri.into(), file);
        assert!(ws.accept((ws.revision, analysis)));
        let (server, client) = Connection::memory();
        ws.publish(&server, enc).unwrap();
        let mut notifications: BTreeMap<_, _> = client
            .receiver
            .try_iter()
            .map(|message| {
                let Message::Notification(n) = message else {
                    panic!("expected notification")
                };
                (n.method, n.params)
            })
            .collect();
        assert_eq!(
            notifications.remove("window/logMessage"),
            Some(json!({
                "type": 1, "message":"file:///A.scala: Expected 0 arguments, got 1"
            }))
        );
        assert_eq!(
            notifications.remove("textDocument/publishDiagnostics"),
            Some(json!({
                "uri":uri, "version":1, "diagnostics":[]
            }))
        );
        assert!(notifications.is_empty());
    }

    #[test]
    fn late_results_cannot_replace_current_diagnostics_or_definitions() {
        let mut ws = Workspace::default();
        let id = "file:///B.scala";
        let enc = PositionEncoding::Utf16;
        let open = json!({"textDocument":{"uri":id,"version":1,"text":"😀ab"}});
        assert!(ws.changed("textDocument/didOpen", &open, enc));
        let edit = json!({"textDocument":{"uri":id,"version":2},"contentChanges":[
            {"range":{"start":{"line":0,"character":2},"end":{"line":0,"character":3}},"text":"long"},
            {"range":{"start":{"line":0,"character":6},"end":{"line":0,"character":7}},"text":"!"}]});
        assert!(ws.changed("textDocument/didChange", &edit, enc));
        assert_eq!(ws.docs[id].text.as_str(), "😀long!");
        assert!(!ws.changed("textDocument/didChange", &edit, enc));
        let mut analysis = Analysis::default();
        analysis.files.insert(id.into(), FileResult::default());
        assert!(ws.accept((2, analysis)));
        assert!(!ws.accept((1, Analysis::default())));
        assert!(ws.ready.unwrap().files.contains_key(id));
    }
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;
    use dotty::core::DocumentText;
    use dotty::{AnalysisCancelled, AnalysisControl};
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Budget {
        calls: AtomicUsize,
        allowed: usize,
    }
    impl AnalysisControl for Budget {
        fn check(&self) -> Result<(), AnalysisCancelled> {
            if self.calls.fetch_add(1, Ordering::Relaxed) < self.allowed {
                Ok(())
            } else {
                Err(AnalysisCancelled)
            }
        }
    }
    fn documents(parameter: &str) -> Documents {
        [
            (
                "file:///Ops.scala",
                format!("class Ops {{ def take({parameter}: Int): Int = {parameter} }}"),
            ),
            (
                "file:///Use.scala",
                "class Use { def run(o: Ops): Int = o.take(1) }".to_owned(),
            ),
        ]
        .into_iter()
        .map(|(uri, text)| {
            (
                uri.into(),
                Document {
                    version: 1,
                    text: Arc::new(DocumentText::new(text).unwrap()),
                },
            )
        })
        .collect()
    }

    #[test]
    fn worker_discards_interrupted_revisions_and_checks_the_latest_documents() {
        let (send, jobs) = unbounded();
        let (done, completed) = unbounded();
        let handle = thread::spawn(move || worker(jobs, done, None));
        let first = Arc::new(Budget {
            calls: AtomicUsize::new(0),
            allowed: 16,
        });
        let second = Arc::new(Budget {
            calls: AtomicUsize::new(0),
            allowed: 16,
        });
        send.send((
            1,
            documents("old"),
            first.clone() as Arc<dyn AnalysisControl>,
        ))
        .unwrap();
        send.send((
            2,
            documents("middle"),
            second.clone() as Arc<dyn AnalysisControl>,
        ))
        .unwrap();
        let latest = documents("latest");
        send.send((
            3,
            latest.clone(),
            Arc::new(dotty::CancellationToken::new()) as Arc<dyn AnalysisControl>,
        ))
        .unwrap();
        drop(send);
        handle.join().unwrap();
        assert!(first.calls.load(Ordering::Relaxed) >= 17);
        assert!(second.calls.load(Ordering::Relaxed) >= 17);
        let results: Vec<_> = completed.try_iter().collect();
        let [(3, result)] = results.as_slice() else {
            panic!("only the latest revision may be published")
        };
        assert!(result.files.values().all(|f| f.problems.is_empty()));
        let uri = "file:///Use.scala";
        let at = latest[uri].text.as_str().find("(1)").unwrap() as u32 + 1;
        let call = result
            .members
            .call_signature_at(result.source(uri).unwrap(), at)
            .unwrap();
        assert_eq!(&*call.parameters[0].name, "latest");
    }

    #[test]
    fn every_analysis_checkpoint_including_cold_navigation_discards_the_revision() {
        let docs: Documents = [
            (
                "file:///Box.scala",
                "class Box { def pick(old: Int): Int = old; def pick(flag: Boolean): Int = 7 }",
            ),
            (
                "file:///Use.scala",
                "class Use { def run(b: Box): Int = b.pick(40) }",
            ),
        ]
        .into_iter()
        .map(|(uri, text)| {
            (
                uri.into(),
                Document {
                    version: 1,
                    text: Arc::new(DocumentText::new(text.into()).unwrap()),
                },
            )
        })
        .collect();
        let probe = Arc::new(Budget {
            calls: AtomicUsize::new(0),
            allowed: usize::MAX,
        });
        let success = analyze_with_classpath_controlled(&docs, None, probe.clone()).unwrap();
        assert!(success.files.values().all(|f| f.problems.is_empty()));
        let count = probe.calls.load(Ordering::Relaxed);
        assert!(count > 10);
        let (send, jobs) = unbounded();
        let (done, completed) = unbounded();
        let handle = thread::spawn(move || worker(jobs, done, None));
        // Each attempt owns fresh files and therefore cold navigation caches.
        // Derive budgets from this input, without fixing public poll counts.
        for allowed in 0..count {
            send.send((
                allowed as u64,
                docs.clone(),
                Arc::new(Budget {
                    calls: AtomicUsize::new(0),
                    allowed,
                }) as Arc<dyn AnalysisControl>,
            ))
            .unwrap();
        }
        let mut latest = docs.clone();
        latest.get_mut("file:///Box.scala").unwrap().text = Arc::new(DocumentText::new(
            "class Box { def pick(latest: Int): Int = latest; def pick(flag: Boolean): Int = 7 }".into()
        ).unwrap());
        let revision = count as u64 + 1;
        send.send((
            revision,
            latest,
            Arc::new(dotty::CancellationToken::new()) as Arc<dyn AnalysisControl>,
        ))
        .unwrap();
        drop(send);
        handle.join().unwrap();
        let results: Vec<_> = completed.try_iter().collect();
        let [(published, result)] = results.as_slice() else {
            panic!("cancelled navigation must not publish partial views")
        };
        assert_eq!(*published, revision);
        assert!(result.files.values().all(|f| f.problems.is_empty()));
        let source = result.source("file:///Use.scala").unwrap();
        let at = docs["file:///Use.scala"]
            .text
            .as_str()
            .find("(40)")
            .unwrap() as u32
            + 1;
        let signature = result.members.call_signature_at(source, at).unwrap();
        assert_eq!(&*signature.parameters[0].name, "latest");
        assert_eq!(
            signature.call.target.source,
            result.source("file:///Box.scala").unwrap()
        );
    }

    #[test]
    fn worker_discards_analyses_cancelled_at_provisional_index_publication() {
        let docs: Documents = [
            ("file:///Box.scala", "class Box[T] { def pick(a: T, b: Int, flag: Boolean, tail: Int): T = a }"),
            ("file:///Use.scala", "class Use { def good(): Int = 7; def run(b: Box[Boolean]): Any = b.pick(true,1,false,\n}"),
        ].into_iter().map(|(uri, text)| (uri.into(), Document {
            version: 3, text: Arc::new(DocumentText::new(text.into()).unwrap())
        })).collect();
        let probe = Arc::new(Budget {
            calls: AtomicUsize::new(0),
            allowed: usize::MAX,
        });
        let success = analyze_with_classpath_controlled(&docs, None, probe.clone()).unwrap();
        let source = success.source("file:///Use.scala").unwrap();
        let at = docs["file:///Use.scala"].text.as_str().find('\n').unwrap() as u32;
        assert_eq!(
            success.unfinished.at(source, at).unwrap().candidates[0].active_parameter,
            Some(3)
        );
        let count = probe.calls.load(Ordering::Relaxed);
        assert!(count > 10);
        let (send, jobs) = unbounded();
        let (done, completed) = unbounded();
        let handle = thread::spawn(move || worker(jobs, done, None));
        // The probe derives the budget from this input. The last index check
        // precedes the final analysis publication check; no fixed poll count is
        // part of the production API. Earlier typing has already committed.
        for revision in [1, 2] {
            send.send((
                revision,
                docs.clone(),
                Arc::new(Budget {
                    calls: AtomicUsize::new(0),
                    allowed: count - 2,
                }) as Arc<dyn AnalysisControl>,
            ))
            .unwrap();
        }
        send.send((
            3,
            docs,
            Arc::new(dotty::CancellationToken::new()) as Arc<dyn AnalysisControl>,
        ))
        .unwrap();
        drop(send);
        handle.join().unwrap();
        let results: Vec<_> = completed.try_iter().collect();
        let [(3, latest)] = results.as_slice() else {
            panic!("interrupted indexes must not publish")
        };
        let help = latest.unfinished.at(source, at).unwrap();
        assert_eq!(help.candidates[0].active_parameter, Some(3));
        assert_eq!(
            help.candidates[0].result.as_named().unwrap().name.as_ref(),
            "Boolean"
        );
        assert!(latest.members.symbol_at(source, at - 5).is_none());
    }

    #[test]
    fn worker_discards_interrupted_scans_and_publishes_only_the_fresh_revision() {
        let text = format!(
            "/* {} */ class C {{ def value(): Int = 40 }}",
            "a".repeat(16_384)
        );
        let value_offset = text.find("value").unwrap() as u32;
        let raw_probe = Arc::new(Budget {
            allowed: usize::MAX,
            calls: AtomicUsize::new(0),
        });
        let mut raw = dotty::lexer::RawLexer::new(&text)
            .unwrap()
            .controlled(raw_probe.clone());
        assert!(raw.next().unwrap().is_some());
        let allowed = raw_probe.calls.load(Ordering::Relaxed) / 2;
        assert!(allowed > 10);
        let docs: Documents = [(
            "file:///C.scala".into(),
            Document {
                version: 3,
                text: Arc::new(DocumentText::new(text).unwrap()),
            },
        )]
        .into();
        let (send, jobs) = unbounded();
        let (done, completed) = unbounded();
        let handle = thread::spawn(move || worker(jobs, done, None));
        for revision in [1, 2] {
            send.send((
                revision,
                docs.clone(),
                Arc::new(Budget {
                    allowed,
                    calls: AtomicUsize::new(0),
                }) as Arc<dyn AnalysisControl>,
            ))
            .unwrap();
        }
        send.send((
            3,
            docs,
            Arc::new(dotty::CancellationToken::new()) as Arc<dyn AnalysisControl>,
        ))
        .unwrap();
        drop(send);
        handle.join().unwrap();
        let results: Vec<_> = completed.try_iter().collect();
        let [(3, current)] = results.as_slice() else {
            panic!("interrupted scans cannot publish")
        };
        assert!(current.files.values().all(|f| f.problems.is_empty()));
        let source = current.source("file:///C.scala").unwrap();
        let at = current
            .members
            .symbol_info_at(source, value_offset)
            .unwrap();
        assert_eq!(&*at.1.name, "value");
    }

    #[test]
    fn worker_discards_revisions_interrupted_during_binding_naming_projection_and_source_indexing()
    {
        let text = format!(
            "class C {{ {} }}",
            (0..64)
                .map(|i| format!("def old{i}(x: Int): Int = x; "))
                .collect::<String>()
        );
        let probe = Arc::new(Budget {
            allowed: usize::MAX,
            calls: AtomicUsize::new(0),
        });
        let mut store = dotty::core::SemanticStore::new();
        dotty::core::Definitions::bootstrap(&mut store);
        let parsed = dotty::parse_source_controlled(
            dotty::core::SourceId::from_index(0),
            &text,
            Default::default(),
            probe.clone(),
        )
        .unwrap();
        let parse_count = probe.calls.load(Ordering::Relaxed);
        let parsed = parsed
            .bind_controlled(&mut store.names, probe.as_ref())
            .unwrap();
        let bound_count = probe.calls.load(Ordering::Relaxed);
        let named = parsed
            .name_controlled(
                "C.scala",
                &mut store,
                &mut dotty::core::Packages::new(),
                probe.as_ref(),
            )
            .unwrap();
        let named_count = probe.calls.load(Ordering::Relaxed);
        let dotty::ClassPreparation::Prepared { file, diagnostics } =
            dotty::ClassPreparation::from_named_controlled(named, &store, probe.as_ref()).unwrap()
        else {
            panic!("the checkpoint probe must prepare a complete class")
        };
        assert!(diagnostics.is_empty());
        let projected_count = probe.calls.load(Ordering::Relaxed);
        let _sources =
            dotty::NamedClassSources::new_controlled([&file], &store, probe.as_ref()).unwrap();
        let indexed_count = probe.calls.load(Ordering::Relaxed);
        assert!(parse_count < bound_count && bound_count < named_count);
        assert!(named_count < projected_count && projected_count < indexed_count);
        let old: Documents = [(
            "file:///C.scala".into(),
            Document {
                version: 1,
                text: Arc::new(DocumentText::new(text).unwrap()),
            },
        )]
        .into();
        let latest: Documents = [(
            "file:///C.scala".into(),
            Document {
                version: 6,
                text: Arc::new(
                    DocumentText::new("class C { def current(): Int = 40 }".into()).unwrap(),
                ),
            },
        )]
        .into();
        let (send, jobs) = unbounded();
        let (done, completed) = unbounded();
        let handle = thread::spawn(move || worker(jobs, done, None));
        let budgets: Vec<_> = [
            2 + parse_count + (bound_count - parse_count) / 2,
            2 + named_count - 1,
            2 + named_count + (projected_count - named_count) / 2,
            2 + projected_count + (indexed_count - projected_count) / 2,
            2 + indexed_count - 1,
        ]
        .into_iter()
        .map(|allowed| {
            Arc::new(Budget {
                allowed,
                calls: AtomicUsize::new(0),
            })
        })
        .collect();
        // Two checks precede the first parse in analyze_with_classpath_controlled.
        // Derived budgets stop within binding, at naming's final check, within
        // post-commit class projection, within declaration indexing and at the final collection publication check.
        for (i, budget) in budgets.iter().enumerate() {
            send.send((
                i as u64 + 1,
                old.clone(),
                budget.clone() as Arc<dyn AnalysisControl>,
            ))
            .unwrap();
        }
        send.send((
            6,
            latest,
            Arc::new(dotty::CancellationToken::new()) as Arc<dyn AnalysisControl>,
        ))
        .unwrap();
        drop(send);
        handle.join().unwrap();
        assert!(
            budgets
                .iter()
                .all(|b| b.calls.load(Ordering::Relaxed) > b.allowed)
        );
        let results: Vec<_> = completed.try_iter().collect();
        let [(6, current)] = &results[..] else {
            panic!("interrupted preparation must never publish")
        };
        assert!(current.files.values().all(|f| f.problems.is_empty()));
        let source = current.source("file:///C.scala").unwrap();
        let info = current.members.symbol_info_at(source, 14).unwrap();
        assert_eq!(&*info.1.name, "current");
    }

    #[test]
    fn accepted_document_changes_cancel_active_analysis_but_ignored_versions_do_not() {
        let mut ws = Workspace::default();
        let enc = PositionEncoding::Utf16;
        assert!(ws.changed(
            "textDocument/didOpen",
            &json!({"textDocument":{"uri":"file:///A.scala","version":1,"text":"class A"}}),
            enc
        ));
        let (_, _, control) = ws.job();
        let edit = json!({"textDocument":{"uri":"file:///A.scala","version":1},"contentChanges":[{"text":"class B"}]});
        assert!(!ws.changed("textDocument/didChange", &edit, enc));
        assert!(control.check().is_ok());
        let mut edit = edit;
        edit["textDocument"]["version"] = json!(2);
        assert!(ws.changed("textDocument/didChange", &edit, enc));
        assert_eq!(control.check(), Err(AnalysisCancelled));
        let (_, _, next) = ws.job();
        assert!(next.check().is_ok());
    }

    #[test]
    fn worker_discards_recovered_revisions_during_admission_naming_and_projection() {
        let text =
            "class C {\r\n def editing(): Int = /* 😀 */ only(7,\r\n def good(): Int = 40\r\n}";
        let probe = Arc::new(Budget {
            allowed: usize::MAX,
            calls: AtomicUsize::new(0),
        });
        let mut store = dotty::core::SemanticStore::new();
        dotty::core::Definitions::bootstrap(&mut store);
        let parsed = dotty::parse_source_controlled(
            dotty::core::SourceId::from_index(0),
            text,
            Default::default(),
            probe.clone(),
        )
        .unwrap()
        .bind_controlled(&mut store.names, probe.as_ref())
        .unwrap();
        let bound_count = probe.calls.load(Ordering::Relaxed);
        let named = parsed
            .name_recovering_calls_controlled(
                "C.scala",
                &mut store,
                &mut dotty::core::Packages::new(),
                probe.as_ref(),
            )
            .unwrap();
        let named_count = probe.calls.load(Ordering::Relaxed);
        let dotty::ClassPreparation::Prepared { file, diagnostics } =
            dotty::ClassPreparation::from_named_controlled(named, &store, probe.as_ref()).unwrap()
        else {
            panic!()
        };
        let projected_count = probe.calls.load(Ordering::Relaxed);
        assert_eq!(file.recovered_bodies().len(), 1);
        assert!(!diagnostics.is_empty());
        let old: Documents = [(
            "file:///C.scala".into(),
            Document {
                version: 1,
                text: Arc::new(DocumentText::new(text.into()).unwrap()),
            },
        )]
        .into();
        let latest: Documents = [(
            "file:///C.scala".into(),
            Document {
                version: 5,
                text: Arc::new(
                    DocumentText::new("class C { def current(): Int = 40 }".into()).unwrap(),
                ),
            },
        )]
        .into();
        let (send, jobs) = unbounded();
        let (done, completed) = unbounded();
        let handle = thread::spawn(move || worker(jobs, done, None));
        // Analysis entry and its first file check precede this probe. Stop at
        // admission entry, final naming, and inside/final recovered projection.
        let budgets: Vec<_> = [
            2 + bound_count + 1,
            2 + named_count - 1,
            2 + named_count + (projected_count - named_count) / 2,
            2 + projected_count - 1,
        ]
        .into_iter()
        .map(|allowed| {
            Arc::new(Budget {
                allowed,
                calls: AtomicUsize::new(0),
            })
        })
        .collect();
        for (i, budget) in budgets.iter().enumerate() {
            send.send((
                i as u64 + 1,
                old.clone(),
                budget.clone() as Arc<dyn AnalysisControl>,
            ))
            .unwrap();
        }
        send.send((
            5,
            latest,
            Arc::new(dotty::CancellationToken::new()) as Arc<dyn AnalysisControl>,
        ))
        .unwrap();
        drop(send);
        handle.join().unwrap();
        assert!(
            budgets
                .iter()
                .all(|b| b.calls.load(Ordering::Relaxed) > b.allowed)
        );
        let results: Vec<_> = completed.try_iter().collect();
        let [(5, current)] = &results[..] else {
            panic!("interrupted recovery must not publish")
        };
        assert!(current.files.values().all(|f| f.problems.is_empty()));
        assert_eq!(
            &*current
                .members
                .symbol_info_at(current.source("file:///C.scala").unwrap(), 14)
                .unwrap()
                .1
                .name,
            "current"
        );
    }
}
