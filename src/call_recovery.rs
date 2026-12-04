//! Admission of intact method declarations surrounding bounded call recovery.
use std::collections::{HashMap, HashSet};

use crate::core::{AstArena, SourceId, TreeId, TreeKind, Untyped, ast::UntypedNode};
use crate::{ParsedSource, SyntaxDiagnostic, source_declarations::Declaration};

/// An intact method declaration whose body contains an unfinished call.
/// IDs require the original naming session and unmodified parse. Diagnostics
/// retain their original payloads and locations, including a recovery boundary
/// on the next declaration. Admission does not establish a valid method body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoveredMethodBody {
    /// Canonical method symbol and its original definition tree.
    pub declaration: Declaration,
    /// Unfinished applications belonging to this body, in written order.
    pub applications: Box<[TreeId<Untyped>]>,
    /// Original parser diagnostics owned by these applications, in emission order.
    pub diagnostics: Box<[SyntaxDiagnostic]>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct BodyRecovery {
    pub method: TreeId<Untyped>,
    pub applications: Vec<TreeId<Untyped>>,
    pub diagnostics: Vec<usize>,
}

impl ParsedSource<SyntaxDiagnostic> {
    /// Whether all syntax findings have bounded unfinished-call provenance in
    /// ordinary class method bodies with intact headers. This read-only predicate performs no
    /// naming or typing. Unrelated lexer/parser findings, missing enclosing
    /// class closers and unavailable ownership yield `false`.
    /// Ownership traversal covers applications, receivers, parentheses and eager
    /// block initializers, within 64 levels and 4096 visited nodes per body.
    /// Use the original unmodified parse, bound interner and diagnostic list.
    /// Actual naming/projection may still reject an otherwise eligible source.
    pub fn supports_call_recovery(&self) -> bool {
        !self.diagnostics.is_empty() && self.call_body_recovery().is_some()
    }

    /// Checks the same bounded admission as [`Self::supports_call_recovery`]
    /// with cooperative control through diagnostic provenance, call-list and
    /// method ownership traversal. `Ok(false)` is an ordinary ineligible parse;
    /// interruption is [`crate::AnalysisCancelled`], never a syntax finding.
    /// Checks include entry and final classification, even for empty/ineligible
    /// input. This borrows the original bound parse read-only, leaves all trees,
    /// metadata and diagnostic payloads intact, and performs no naming or typing.
    /// Retry this same unmodified parse with a fresh control. Sorting, allocation
    /// and individual equality helpers finish between checks; no stable poll count
    /// or latency bound is promised. The 64-level/4096-node body limits remain.
    pub fn supports_call_recovery_controlled(
        &self,
        control: &dyn crate::AnalysisControl,
    ) -> Result<bool, crate::AnalysisCancelled> {
        control.check()?;
        if self.diagnostics.is_empty() {
            control.check()?;
            return Ok(false);
        }
        self.call_body_recovery_controlled(control)
            .map(|result| result.is_some())
    }

    pub(crate) fn call_body_recovery(&self) -> Option<Vec<BodyRecovery>> {
        self.classify(|| Some(()))
    }

    pub(crate) fn call_body_recovery_controlled(
        &self,
        control: &dyn crate::AnalysisControl,
    ) -> Result<Option<Vec<BodyRecovery>>, crate::AnalysisCancelled> {
        control.check()?;
        let mut cancelled = false;
        let result = self.classify(|| match control.check() {
            Ok(()) => Some(()),
            Err(_) => {
                cancelled = true;
                None
            }
        });
        if cancelled {
            return Err(crate::AnalysisCancelled);
        }
        control.check()?;
        Ok(result)
    }

    fn classify(&self, mut check: impl FnMut() -> Option<()>) -> Option<Vec<BodyRecovery>> {
        check()?;
        let parser = &self.syntax;
        if self.diagnostics.len() != parser.diagnostics.len() {
            return None;
        }
        for diagnostic in &self.diagnostics {
            check()?;
            if !matches!(diagnostic, SyntaxDiagnostic::Parser(_)) {
                return None;
            }
        }
        // Binding preserves the parser's list; the facade sorts its combined
        // findings by span. Compare multisets without changing provenance indices.
        let mut original = Vec::new();
        for diagnostic in &parser.diagnostics {
            check()?;
            original.push(diagnostic);
        }
        original.sort_by_key(|d| d.span().start());
        check()?;
        for (a, b) in self.diagnostics.iter().zip(original) {
            check()?;
            if !matches!(a, SyntaxDiagnostic::Parser(d) if d==b) {
                return None;
            }
        }
        let source = parser.call_names.source();
        // Index provenance once. First-list precedence matches recovery_owner;
        // an attributed diagnostic still requires an unfinished application.
        let mut diagnostic_owners = vec![None; parser.diagnostics.len()];
        let mut unfinished = HashSet::new();
        for list in parser.call_arguments.iter() {
            check()?;
            if list.unfinished == Some(list.application) {
                unfinished.insert(list.application);
            }
            for &diagnostic in &list.recovery_diagnostics {
                check()?;
                if let Some(owner) = diagnostic_owners.get_mut(diagnostic) {
                    owner.get_or_insert(list.application);
                }
            }
        }
        let mut targets = HashSet::new();
        for owner in &diagnostic_owners {
            check()?;
            let application = (*owner)?;
            if !unfinished.contains(&application) {
                return None;
            }
            targets.insert(application);
        }
        if targets.is_empty() {
            return Some(Vec::new());
        }
        let mut members = HashSet::new();
        for (_, node) in parser.ast.iter() {
            check()?;
            if let TreeKind::Template(template) = &node.kind {
                for &member in &template.body {
                    check()?;
                    members.insert(member);
                }
            }
        }
        let mut owners = HashMap::new();
        for (method, node) in parser.ast.iter() {
            check()?;
            let TreeKind::DefDef(def) = &node.kind else {
                continue;
            };
            if !members.contains(&method) || node.position.is_none_or(|p| p.source() != source) {
                continue;
            }
            let Some(rhs) = def.rhs else { continue };
            visit_targets(
                &parser.ast,
                source,
                rhs,
                &targets,
                |application| {
                    owners
                        .entry(application)
                        .and_modify(|owner| *owner = None)
                        .or_insert(Some(method));
                },
                &mut check,
            )?;
        }
        let mut methods = HashMap::new();
        let mut applications_seen = HashSet::new();
        for (i, owner) in diagnostic_owners.into_iter().enumerate() {
            check()?;
            let application = owner?;
            let method = (*owners.get(&application)?)?;
            let entry = methods.entry(method).or_insert_with(|| BodyRecovery {
                method,
                applications: Vec::new(),
                diagnostics: Vec::new(),
            });
            if applications_seen.insert((method, application)) {
                entry.applications.push(application);
            }
            entry.diagnostics.push(i);
        }
        let mut result = Vec::new();
        for body in methods.into_values() {
            check()?;
            result.push(body);
        }
        result.sort_by_key(|r| {
            parser
                .ast
                .get(r.method)
                .position
                .unwrap()
                .span()
                .range()
                .start()
        });
        for body in &mut result {
            check()?;
            body.applications
                .sort_by_key(|&id| parser.ast.get(id).position.unwrap().span().range().start());
        }
        check()?;
        Some(result)
    }
}

// Match the old per-target DFS's prefix exactly: targets visited before a
// malformed node or exhausted budget retain their ownership evidence. Each
// method is traversed once for all requested applications, rather than once
// per diagnostic. Source positions, traversal order and bounds are unchanged.
fn visit_targets(
    arena: &AstArena<Untyped>,
    source: SourceId,
    root: TreeId<Untyped>,
    targets: &HashSet<TreeId<Untyped>>,
    mut found: impl FnMut(TreeId<Untyped>),
    mut check: impl FnMut() -> Option<()>,
) -> Option<()> {
    let mut work = vec![(root, 0)];
    let mut visited = HashSet::new();
    while let Some((tree, depth)) = work.pop() {
        check()?;
        if depth > 64 || visited.len() == 4096 {
            return Some(());
        }
        if !visited.insert(tree) {
            continue;
        }
        let Some(node) = arena.try_get(tree) else {
            return Some(());
        };
        if node.position.is_none_or(|p| p.source() != source) {
            return Some(());
        }
        if targets.contains(&tree) {
            found(tree);
        }
        let mut exhausted = false;
        let mut add = |tree| {
            check()?;
            if work.len() < 4096 {
                work.push((tree, depth + 1));
            } else {
                exhausted = true;
            }
            Some(())
        };
        match &node.kind {
            TreeKind::Apply(a) => {
                add(a.function)?;
                for &a in &a.args {
                    add(a)?;
                }
            }
            TreeKind::TypeApply(a) => add(a.function)?,
            TreeKind::Select(s) => add(s.qualifier)?,
            TreeKind::NamedArg(a) => add(a.arg)?,
            TreeKind::PhaseSpecific(UntypedNode::Parens(p)) => add(p.inner)?,
            TreeKind::Block(b) => {
                for &s in &b.stats {
                    add(s)?;
                }
                add(b.expr)?;
            }
            TreeKind::ValDef(v)
                if matches!(
                    v.metadata.modifiers.as_slice(),
                    [] | [crate::core::ast::Modifier::Var] | [crate::core::ast::Modifier::Final]
                ) =>
            {
                if let Some(rhs) = v.rhs {
                    add(rhs)?;
                }
            }
            _ => {}
        }
        if exhausted {
            return Some(());
        }
    }
    Some(())
}

#[cfg(test)]
mod tests;
