//! Private adapters for the operational signal carried through legacy helpers.
use crate::{AnalysisCancelled, AnalysisControl, AnalysisError, typer::TyperError};
use std::sync::Arc;

pub(crate) type Control = Option<Arc<dyn AnalysisControl>>;

pub(crate) fn typer_error(error: AnalysisError<TyperError>) -> TyperError {
    match error {
        AnalysisError::Cancelled(_) => TyperError::AnalysisCancelled,
        AnalysisError::Failed(error) => error,
    }
}

pub(crate) fn classify<E>(error: E, cancelled: bool) -> AnalysisError<E> {
    if cancelled {
        AnalysisError::Cancelled(AnalysisCancelled)
    } else {
        AnalysisError::Failed(error)
    }
}

pub(crate) fn check(control: Option<&dyn AnalysisControl>) -> Result<(), AnalysisCancelled> {
    control.map_or(Ok(()), AnalysisControl::check)
}

#[cfg(test)]
mod tests;
