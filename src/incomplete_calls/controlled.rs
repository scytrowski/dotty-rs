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
