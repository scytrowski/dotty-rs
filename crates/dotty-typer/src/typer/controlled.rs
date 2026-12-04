//! Controlled entry points keep interruption outside the original typing failure.
use super::*;
use dotty_core::{AnalysisCancelled, AnalysisControl, AnalysisError};
use std::sync::Arc;

/// A typer whose operations cooperatively observe one caller-owned control.
///
/// Signature, body and expression operations restore interrupted transaction
/// checkpoints, including resolver state, diagnostics and source-to-typed bindings.
/// Inspection methods retain earlier successful prefix/callback operations; see
/// their disposable-session contract. Earlier committed operations remain available. Cancellation is sticky for this driver;
/// call [`Self::into_uncontrolled`] and install a fresh control for a retry.
/// Polls occur during signature completion, expression traversal and immediately
/// before transaction commit. External resolvers/callbacks must return before a
/// poll can observe cancellation; this API supplies no wall-clock deadline.
/// All stores, arenas and IDs keep [`SourceTyper`]'s single-session obligations.
///
/// ```
/// use std::sync::Arc;
/// use dotty_core::{AnalysisCancelled, AnalysisError, AstArena, CancellationToken,
///     Definitions, Packages, SemanticStore, SourceId, SourceSemanticIndex};
/// use dotty_typer::SourceTyper;
/// let mut store = SemanticStore::new();
/// let defs = Definitions::bootstrap(&mut store);
/// let ast = AstArena::new();
/// let index = SourceSemanticIndex::new();
/// let packages = Packages::new();
/// let token = Arc::new(CancellationToken::new());
/// token.cancel();
/// let mut typer = SourceTyper::new(&ast, SourceId::from_index(1), &index,
///     &mut store, defs, &packages).controlled(token);
/// assert!(matches!(typer.complete_symbol(defs.any_class),
///     Err(AnalysisError::Cancelled(AnalysisCancelled))));
/// assert!(typer.state().typed_ast().iter().next().is_none());
/// ```
pub struct ControlledSourceTyper<'a> {
    inner: SourceTyper<'a>,
}

impl<'a> SourceTyper<'a> {
    /// Enables cooperative cancellation while preserving typed language errors.
    /// The returned driver separates `AnalysisError::Cancelled` from `Failed`.
    /// Existing uncontrolled operations retain their original signatures and behavior.
    pub fn controlled(mut self, control: Arc<dyn AnalysisControl>) -> ControlledSourceTyper<'a> {
        self.analysis_control = Some(control);
        ControlledSourceTyper { inner: self }
    }
}

impl SourceTyper<'_> {
    pub(super) fn poll_cancellation(&self) -> Result<(), TyperError> {
        if let Some(control) = &self.analysis_control
            && (self.cancellation_observed.get() || control.check().is_err())
        {
            self.cancellation_observed.set(true);
            return Err(TyperError::AnalysisCancelled);
        }
        Ok(())
    }
}

impl<'a> ControlledSourceTyper<'a> {
    fn run<T>(
        &mut self,
        operation: impl FnOnce(&mut SourceTyper<'a>) -> Result<T, TyperError>,
    ) -> Result<T, AnalysisError<TyperError>> {
        self.inner
            .poll_cancellation()
            .map_err(|_| AnalysisError::Cancelled(AnalysisCancelled))?;
        let result = operation(&mut self.inner);
        if self.inner.cancellation_observed.get() {
            Err(AnalysisError::Cancelled(AnalysisCancelled))
        } else {
            result.map_err(AnalysisError::Failed)
        }
    }

    /// Attempts a signature atomically, retaining its original `BlockedOn` outcome.
    /// Cancellation leaves that attempt unpublished and restores its mutations.
    pub fn try_complete_signature(
        &mut self,
        symbol: SymbolId,
        in_batch: impl FnOnce(SymbolId) -> bool,
    ) -> Result<SignatureCompletion, AnalysisError<TyperError>> {
        self.run(|typer| typer.try_complete_signature(symbol, in_batch))
    }

    /// Atomically publishes signature mappings into a same-session index.
    /// Returns the canonical arena on every outcome. Cancellation restores the
    /// supplied bindings even if requested immediately after the merge; earlier
    /// bindings and committed typed roots remain intact.
    pub fn try_complete_signature_into(
        mut self,
        symbol: SymbolId,
        in_batch: impl FnOnce(SymbolId) -> bool,
        bindings: &mut SourceTypedIndex,
    ) -> (
        AstArena<Typed>,
        Result<SignatureCompletion, AnalysisError<TyperError>>,
    ) {
        let before = bindings.clone();
        let result = self.run(|typer| {
            typer.try_complete_signature_with(symbol, in_batch, |index| {
                bindings.merge(std::mem::take(index)).map_err(|error| {
                    TyperError::ConflictingTypedExpression {
                        source: error.source,
                        tree_index: error.untyped.index(),
                        existing: error.existing.index(),
                        attempted: error.attempted.index(),
                    }
                })
            })
        });
        if matches!(result, Err(AnalysisError::Cancelled(_))) {
            *bindings = before;
        }
        (self.inner.into_typed_ast(), result)
    }

    /// Completes one source declaration with the original atomic rollback contract.
    pub fn complete_symbol(
        &mut self,
        symbol: SymbolId,
    ) -> Result<TypeId, AnalysisError<TyperError>> {
        self.run(|typer| typer.complete_symbol(symbol))
    }

    /// Types a method definition, restoring the interrupted member on cancellation.
    pub fn type_method_definition(
        &mut self,
        tree: TreeId<Untyped>,
    ) -> Result<TreeId<Typed>, AnalysisError<TyperError>> {
        self.run(|typer| typer.type_method_definition(tree))
    }

    /// Types a field initializer, retaining earlier committed members on interruption.
    pub fn type_field_initializer(
        &mut self,
        field: SymbolId,
    ) -> Result<TreeId<Typed>, AnalysisError<TyperError>> {
        self.run(|typer| typer.type_field_initializer(field))
    }

    /// Types an expression atomically in its original lexical context.
    pub fn type_expression(
        &mut self,
        tree: TreeId<Untyped>,
        context: ExpressionContext,
    ) -> Result<TreeId<Typed>, AnalysisError<TyperError>> {
        self.run(|typer| typer.type_expression(tree, context))
    }

    /// Checks an expression against a same-session expected type, with rollback.
    pub fn type_expression_expected(
        &mut self,
        tree: TreeId<Untyped>,
        context: ExpressionContext,
        expected: TypeId,
    ) -> Result<TreeId<Typed>, AnalysisError<TyperError>> {
        self.run(|typer| typer.type_expression_expected(tree, context, expected))
    }

    /// Inspects a method expression using the same lexical subset as
    /// [`SourceTyper::inspect_method_expression`]. The temporary driver inherits
    /// this control for prefix typing and callback operations. Cancellation is
    /// reported even if the callback handles a nested typing error.
    ///
    /// Each internal typing operation keeps its rollback contract. Earlier
    /// successful prefix/callback operations can retain semantic allocations;
    /// the whole inspection is not an atomic transaction. Use a disposable
    /// revision and discard its output on interruption. Callback contexts and
    /// typed trees are temporary; copy owned presentation data before returning.
    /// Callbacks must return before cancellation can be observed.
    pub fn inspect_method_expression<T>(
        &mut self,
        owner: SymbolId,
        target: TreeId<Untyped>,
        inspect: impl FnOnce(&mut SourceTyper<'_>, ExpressionContext) -> T,
    ) -> Result<Option<T>, AnalysisError<TyperError>> {
        self.run(|typer| typer.inspect_method_expression(owner, target, inspect))
    }

    /// Inspects primary parent operands in the original uninitialized receiver
    /// context, inheriting control through constructor completion and callback
    /// typing. Uses [`SourceTyper::inspect_parent_arguments`]'s identity/subset
    /// checks and the same per-operation allocation contract as
    /// [`Self::inspect_method_expression`]. Discard the disposable revision on
    /// interruption; no callback value is returned after observed cancellation.
    pub fn inspect_parent_arguments<T>(
        &mut self,
        class: SymbolId,
        parent: TreeId<Untyped>,
        inspect: impl FnOnce(&mut SourceTyper<'_>, ExpressionContext) -> T,
    ) -> Result<Option<T>, AnalysisError<TyperError>> {
        self.run(|typer| typer.inspect_parent_arguments(class, parent, inspect))
    }

    /// Borrows committed state for queries; does not expose uncontrolled mutation.
    pub fn state(&self) -> &SourceTyper<'a> {
        &self.inner
    }

    /// Returns earlier committed output after either completion or interruption.
    pub fn into_typed_output(self) -> TypedSourceOutput {
        self.inner.into_typed_output()
    }

    /// Returns the canonical typed arena, including earlier committed operations.
    pub fn into_typed_ast(self) -> AstArena<Typed> {
        self.inner.into_typed_ast()
    }

    /// Disables control without discarding committed state. Install a fresh control
    /// before retrying an interrupted operation; the old token stays cancelled.
    pub fn into_uncontrolled(mut self) -> SourceTyper<'a> {
        self.inner.analysis_control = None;
        self.inner.cancellation_observed.set(false);
        self.inner
    }
}
