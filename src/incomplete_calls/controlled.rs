//! Keep the ordinary path free of an allocated control while sharing capture logic.
use super::*;
use crate::typer::{ControlledSourceTyper, TyperError};

pub(super) enum ProbeTyper<'a> {
    Ordinary(SourceTyper<'a>),
    Controlled(ControlledSourceTyper<'a>),
}

impl<'a> ProbeTyper<'a> {
    pub(super) fn new(typer: SourceTyper<'a>, control: &crate::analysis_control::Control) -> Self {
        match control {
            Some(control) => Self::Controlled(typer.controlled(control.clone())),
            None => Self::Ordinary(typer),
        }
    }

    pub(super) fn inspect_method_expression<T>(
        &mut self,
        owner: SymbolId,
        tree: TreeId<Untyped>,
        inspect: impl FnOnce(&mut SourceTyper<'_>, ExpressionContext) -> T,
    ) -> Result<Option<T>, TyperError> {
        match self {
            Self::Ordinary(typer) => typer.inspect_method_expression(owner, tree, inspect),
            Self::Controlled(typer) => typer
                .inspect_method_expression(owner, tree, inspect)
                .map_err(crate::analysis_control::typer_error),
        }
    }

    pub(super) fn inspect_parent_arguments<T>(
        &mut self,
        class: SymbolId,
        tree: TreeId<Untyped>,
        inspect: impl FnOnce(&mut SourceTyper<'_>, ExpressionContext) -> T,
    ) -> Result<Option<T>, TyperError> {
        match self {
            Self::Ordinary(typer) => typer.inspect_parent_arguments(class, tree, inspect),
            Self::Controlled(typer) => typer
                .inspect_parent_arguments(class, tree, inspect)
                .map_err(crate::analysis_control::typer_error),
        }
    }
}

/// Transport cancellation through the Option-returning candidate helpers without
/// confusing it with an unsupported/invalid navigation target. Only requested
/// provider files are prepared; unused files keep their lazy cache untouched.
pub(super) struct Navigation<'a> {
    control: Option<&'a dyn crate::AnalysisControl>,
    cancelled: std::cell::Cell<bool>,
}
impl<'a> Navigation<'a> {
    pub(super) fn new(control: Option<&'a dyn crate::AnalysisControl>) -> Self {
        Self {
            control,
            cancelled: std::cell::Cell::new(false),
        }
    }
    pub(super) fn get<'b>(&self, file: &'b NamedClassSource) -> Option<&'b crate::SourceFileCalls> {
        if self.cancelled.get() {
            return None;
        }
        match self.control {
            None => file.navigation().ok(),
            Some(control) => match file.navigation_controlled(control) {
                Ok(calls) => Some(calls),
                Err(crate::AnalysisError::Failed(_)) => None,
                Err(crate::AnalysisError::Cancelled(_)) => {
                    self.cancelled.set(true);
                    None
                }
            },
        }
    }
    pub(super) fn check(&self) -> Result<(), crate::AnalysisCancelled> {
        if self.cancelled.get() {
            return Err(crate::AnalysisCancelled);
        }
        let result = crate::analysis_control::check(self.control);
        if result.is_err() {
            self.cancelled.set(true);
        }
        result
    }
}
