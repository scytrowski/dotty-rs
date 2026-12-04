//! Stateful attempts for the ordinary-class headers in a collection of named sources.
use std::collections::HashMap;

use crate::core::{AstArena, Definitions, Packages, SemanticStore, SymbolId, SymbolInfo, Typed};
use crate::{
    ClassHeaderBindings, ClassHeaderFailure, NamedClassSources, SignatureDependencies,
    SignaturePhase,
};

/// Result of a class header attempt and the declarations released for retry.
pub type ClassHeaderAttempt = crate::SignatureAttempt;

/// Owned outcome when the caller stops attempting headers.
/// IDs, types and byte ranges refer to the same session and source versions.
#[derive(Debug)]
pub struct ClassHeaderReport {
    /// Usable classes in input file and declaration order, including recursive completions.
    pub ready: Vec<SymbolId>,
    /// Direct rejections in observation order, beginning with constructor failures.
    pub failures: Vec<ClassHeaderFailure>,
    /// Unresolved dependencies in input file and declaration order.
    pub blockages: Vec<(SymbolId, crate::SignatureBlockage)>,
    /// Classes still requiring an initial attempt or an already released retry,
    /// in input file and declaration order.
    pub remaining: Vec<SymbolId>,
}

/// Header completion for one immutable collection of named files in one session.
/// Holds the same store, arena and source-to-typed bindings across all attempts.
/// The caller chooses which class to attempt and when to retry a waiter.
#[derive(Debug)]
pub struct ClassHeaderPhase<'s, 'file> {
    sources: &'s NamedClassSources<'file>,
    store: &'s mut SemanticStore,
    definitions: Definitions,
    packages: &'s Packages,
    arena: &'s mut AstArena<Typed>,
    bindings: &'s mut ClassHeaderBindings,
    observed: crate::signature_dependencies::ObservedSignatures,
    failures: Vec<ClassHeaderFailure>,
    failure_indices: HashMap<SymbolId, usize>,
}

impl<'s, 'file> ClassHeaderPhase<'s, 'file> {
    /// Prepares all indexed constructors in declaration order and retains every
    /// direct failure. Independent constructors continue after a rejection.
    /// Supply the naming store, its definitions and packages, and the arena and
    /// bindings used for this analysis. These remain available after the phase ends.
    pub fn prepare(
        sources: &'s NamedClassSources<'file>,
        store: &'s mut SemanticStore,
        definitions: Definitions,
        packages: &'s Packages,
        arena: &'s mut AstArena<Typed>,
        bindings: &'s mut ClassHeaderBindings,
    ) -> Self {
        Self::prepare_with_constructor_resolver(
            sources,
            store,
            definitions,
            packages,
            arena,
            bindings,
            crate::core::NoResolver,
        )
    }

    /// As [`Self::prepare`], consulting the supplied resolver while completing
    /// constructor parameter types. Use one resolver with the naming session's
    /// package identities. Its borrow ends after preparation. Independent
    /// constructors continue after failure and retain their own typed reports.
    pub fn prepare_with_constructor_resolver(
        sources: &'s NamedClassSources<'file>,
        store: &'s mut SemanticStore,
        definitions: Definitions,
        packages: &'s Packages,
        arena: &'s mut AstArena<Typed>,
        bindings: &'s mut ClassHeaderBindings,
        resolver: impl crate::core::SymbolResolver,
    ) -> Self {
        let failures = sources
            .constructors_with_resolver(
                sources.classes().map(|(_, c)| c.symbol),
                store,
                definitions,
                packages,
                resolver,
            )
            .filter_map(Result::err)
            .collect::<Vec<_>>();
        let mut phase = Self::new(sources, store, definitions, packages, arena, bindings);
        for failure in failures {
            phase.record_failure(failure);
        }
        phase
    }

    /// Prepares constructors in the same order as [`Self::prepare`] and stops
    /// at the first rejection. Earlier successful constructors remain complete,
    /// and later constructors and header bindings are untouched.
    pub fn try_prepare(
        sources: &'s NamedClassSources<'file>,
        store: &'s mut SemanticStore,
        definitions: Definitions,
        packages: &'s Packages,
        arena: &'s mut AstArena<Typed>,
        bindings: &'s mut ClassHeaderBindings,
    ) -> Result<Self, ClassHeaderFailure> {
        Self::try_prepare_with_constructor_resolver(
            sources,
            store,
            definitions,
            packages,
            arena,
            bindings,
            crate::core::NoResolver,
        )
    }

    /// As [`Self::try_prepare`], using the session's resolver to complete
    /// constructor parameter types. Returns the first typed failure after
    /// rolling back that constructor, retaining earlier successful signatures.
    pub fn try_prepare_with_constructor_resolver(
        sources: &'s NamedClassSources<'file>,
        store: &'s mut SemanticStore,
        definitions: Definitions,
        packages: &'s Packages,
        arena: &'s mut AstArena<Typed>,
        bindings: &'s mut ClassHeaderBindings,
        resolver: impl crate::core::SymbolResolver,
    ) -> Result<Self, ClassHeaderFailure> {
        sources
            .constructors_with_resolver(
                sources.classes().map(|(_, class)| class.symbol),
                store,
                definitions,
                packages,
                resolver,
            )
            .try_for_each(|result| result.map(|_| ()))?;
        Ok(Self::new(
            sources,
            store,
            definitions,
            packages,
            arena,
            bindings,
        ))
    }

    fn new(
        sources: &'s NamedClassSources<'file>,
        store: &'s mut SemanticStore,
        definitions: Definitions,
        packages: &'s Packages,
        arena: &'s mut AstArena<Typed>,
        bindings: &'s mut ClassHeaderBindings,
    ) -> Self {
        Self {
            sources,
            store,
            definitions,
            packages,
            arena,
            bindings,
            observed: crate::signature_dependencies::ObservedSignatures::new(
                SignaturePhase::Headers,
            ),
            failures: Vec::new(),
            failure_indices: HashMap::new(),
        }
    }

    fn record_failure(&mut self, failure: ClassHeaderFailure) -> usize {
        let index = self.failures.len();
        self.observed.graph.record_failure(failure.class);
        self.failure_indices.insert(failure.class, index);
        self.failures.push(failure);
        index
    }

    /// Whether this indexed class has a usable header in the session store.
    /// Includes headers completed recursively in the same file. A class with a
    /// rejected constructor or header is ineligible even if it has stored info.
    pub fn is_ready(&self, class: SymbolId) -> bool {
        self.sources.class(class).is_some()
            && !self.failure_indices.contains_key(&class)
            && matches!(self.store.symbols.info(class), SymbolInfo::Complete(_))
    }

    /// Recorded dependencies for queries about the current attempt sequence.
    /// Inspect a blocked provider here before following it recursively.
    pub fn dependencies(&self) -> &SignatureDependencies {
        &self.observed.graph
    }

    /// Attempts a class and records its outcome. Rejections are retained once
    /// and returned by reference on repeated requests. Blocked and failed
    /// attempts preserve earlier typed trees and bindings. An unindexed class
    /// yields a structural failure without changing the semantic store.
    pub fn attempt(&mut self, class: SymbolId) -> Result<ClassHeaderAttempt, &ClassHeaderFailure> {
        if let Some(&index) = self.failure_indices.get(&class) {
            return Err(&self.failures[index]);
        }
        match self.sources.try_complete_class_header_reported(
            class,
            self.store,
            self.definitions,
            self.packages,
            self.arena,
            self.bindings,
        ) {
            Ok(completion) => Ok(self.observed.record(class, completion, self.store)),
            Err(error) => {
                let source = self.sources.class(class).map(|(file, _)| file.source());
                let index = self.record_failure(ClassHeaderFailure {
                    phase: crate::SemanticPhase::ClassHeader,
                    class,
                    source,
                    error,
                });
                Err(&self.failures[index])
            }
        }
    }

    /// Completes roots in caller order, following each blocked provider immediately.
    /// Roots already ready are skipped. Released waiters run in registration order
    /// before the next root. The observer receives each successful or blocked
    /// attempt, including retries. All symbols belong to the preparation session.
    /// Returns the phase on success, or its first owned rejection or cycle.
    /// Previously committed signatures and bindings survive an error.
    pub fn try_complete_roots(
        self,
        roots: impl IntoIterator<Item = SymbolId>,
        observe: impl FnMut(SymbolId, crate::typer::SignatureCompletion),
    ) -> Result<Self, crate::SignatureRunError<ClassHeaderFailure>> {
        crate::signature_schedule::try_complete_roots(
            self,
            roots,
            Self::is_ready,
            |phase, symbol| phase.attempt(symbol).ok(),
            Self::dependencies,
            Self::into_failure,
            observe,
        )
    }

    /// Visits all indexed classes in source order, then processes released retries
    /// in FIFO order until the queue is empty. Continues independent classes
    /// after direct rejections and leaves cycles in the graph for [`Self::finish`].
    /// Uses this phase's store, arena and header bindings throughout.
    pub fn complete_all(&mut self) {
        let roots = self.sources.classes().map(|(_, class)| class.symbol);
        crate::signature_schedule::complete_all(roots, |id| self.attempt(id).ok());
    }

    /// Stops the phase and moves out the direct error for one class, if present.
    /// Use after a rejected attempt when stopping at the first error. This skips
    /// classification of the remaining graph. Use [`Self::finish`] to keep all errors.
    pub fn into_failure(mut self, class: SymbolId) -> Option<ClassHeaderFailure> {
        let index = *self.failure_indices.get(&class)?;
        Some(self.failures.swap_remove(index))
    }

    /// Ends this phase and releases its borrows of the session. Classification
    /// reads the canonical store and the recorded graph and runs no further
    /// typing. Direct errors move into the result with their original payloads.
    pub fn finish(self) -> ClassHeaderReport {
        let classes = || self.sources.classes().map(|(_, c)| c.symbol);
        let blockages = self.observed.graph.blockages(classes());
        let mut ready = Vec::new();
        let mut remaining = Vec::new();
        for class in classes() {
            if self.is_ready(class) {
                ready.push(class);
            } else if !self.failure_indices.contains_key(&class)
                && self.observed.graph.waiting_on(class).is_none()
            {
                remaining.push(class);
            }
        }
        ClassHeaderReport {
            ready,
            remaining,
            blockages,
            failures: self.failures,
        }
    }
}

impl<'s, 'file> ClassHeaderPhase<'s, 'file> {
    /// Starts a phase before constructor preparation. Call
    /// [`Self::prepare_constructors_controlled`] before attempting headers.
    /// All borrows and identities follow [`Self::prepare`]'s session contract.
    pub fn begin(
        sources: &'s NamedClassSources<'file>,
        store: &'s mut SemanticStore,
        definitions: Definitions,
        packages: &'s Packages,
        arena: &'s mut AstArena<Typed>,
        bindings: &'s mut ClassHeaderBindings,
    ) -> Self {
        Self::new(sources, store, definitions, packages, arena, bindings)
    }

    /// Prepares constructors in declaration order, retaining direct failures once.
    /// Cancellation interrupts only the current constructor. This phase and earlier
    /// completed signatures remain usable; repeat with a fresh control to continue.
    pub fn prepare_constructors_controlled(
        &mut self,
        mut resolver: impl crate::core::SymbolResolver,
        control: std::sync::Arc<dyn crate::AnalysisControl>,
    ) -> Result<(), crate::AnalysisCancelled> {
        for (_, class) in self.sources.classes() {
            control.check()?;
            if self.failure_indices.contains_key(&class.symbol) {
                continue;
            }
            match self.sources.complete_constructor_signature_controlled(
                class.symbol,
                self.store,
                self.definitions,
                self.packages,
                &mut resolver,
                control.clone(),
            ) {
                Ok(_) => {}
                Err(crate::AnalysisError::Cancelled(error)) => return Err(error),
                Err(crate::AnalysisError::Failed(error)) => {
                    self.record_failure(ClassHeaderFailure {
                        phase: crate::SemanticPhase::Constructor,
                        class: class.symbol,
                        source: self.sources.class(class.symbol).map(|(f, _)| f.source()),
                        error,
                    });
                }
            }
        }
        Ok(())
    }

    /// Attempts one header without recording interruption as a failed provider.
    /// A cancelled attempt leaves the phase dependency graph and prior bindings
    /// unchanged. Typed rejections retain the same cache as [`Self::attempt`].
    pub fn attempt_controlled(
        &mut self,
        class: SymbolId,
        control: std::sync::Arc<dyn crate::AnalysisControl>,
    ) -> Result<ClassHeaderAttempt, crate::AnalysisError<&ClassHeaderFailure>> {
        control.check().map_err(crate::AnalysisError::Cancelled)?;
        if let Some(&index) = self.failure_indices.get(&class) {
            return Err(crate::AnalysisError::Failed(&self.failures[index]));
        }
        match self.sources.try_complete_class_header_controlled(
            class,
            self.store,
            self.definitions,
            self.packages,
            self.arena,
            self.bindings,
            control,
        ) {
            Ok(completion) => Ok(self.observed.record(class, completion, self.store)),
            Err(crate::AnalysisError::Cancelled(error)) => {
                Err(crate::AnalysisError::Cancelled(error))
            }
            Err(crate::AnalysisError::Failed(error)) => {
                let index = self.record_failure(ClassHeaderFailure {
                    phase: crate::SemanticPhase::ClassHeader,
                    class,
                    source: self.sources.class(class).map(|(f, _)| f.source()),
                    error,
                });
                Err(crate::AnalysisError::Failed(&self.failures[index]))
            }
        }
    }

    /// Completes the indexed headers and released retries with cooperative control.
    /// Direct rejections remain in the phase report. On cancellation, retain this
    /// phase and run again with a fresh control; all unready roots are revisited.
    pub fn complete_all_controlled(
        &mut self,
        control: std::sync::Arc<dyn crate::AnalysisControl>,
    ) -> Result<(), crate::AnalysisCancelled> {
        control.check()?;
        let roots: Vec<_> = self.sources.classes().map(|(_, c)| c.symbol).collect();
        crate::signature_schedule::complete_all_controlled(roots, |id| {
            control.check()?;
            if self.is_ready(id) {
                return Ok(None);
            }
            match self.attempt_controlled(id, control.clone()) {
                Ok(attempt) => Ok(Some(attempt)),
                Err(crate::AnalysisError::Cancelled(error)) => Err(error),
                Err(crate::AnalysisError::Failed(_)) => Ok(None),
            }
        })
    }
}
