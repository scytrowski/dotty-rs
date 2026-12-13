//! Owned, validated JVM and TASTy artifacts emitted from one source session.
//!
//! This bounded adapter consumes the paired plans and cross-producer proof in
//! [`crate::jvm_tasty_plan`]. It validates the complete TASTy bytes first,
//! links the JVM class to that exact header identifier, then independently
//! decodes both artifacts before returning either one.

use std::error::Error;
use std::fmt;

use dotty_classfile::class_file::{ClassFile, ClassFileError};
use dotty_classfile::constant_pool::PoolRefError;
use dotty_classfile::reader::Reader as ClassFileReader;
use dotty_classfile::tasty_link::TastyLinkId;
use dotty_core::{SourceId, SymbolId};
use dotty_jvm::{GeneratedClass, JvmCodegenError, emit_class_with_tasty_link};
use dotty_jvm_tasty_contract::{
    JvmTastyBatchArtifacts, JvmTastyClassFileArtifact, JvmTastyContractError,
    JvmTastySidecarArtifact, ValidatedJvmTastyClass, validate_classfile_tasty_link,
    validate_jvm_tasty_batch, validate_jvm_tasty_batch_artifacts,
};
use dotty_tasty::tasty::{TastyFile, TastyFileError};
use dotty_tasty_pickler::{PickleError, ValidatedClassStatePlan};

use crate::jvm_tasty_plan::{
    PairedPlanError, with_paired_jvm_tasty_batch_plan, with_paired_jvm_tasty_class_plan,
};

/// Failures while producing and validating a linked in-memory artifact pair.
#[derive(Debug)]
pub enum PairedArtifactError {
    /// The source could not produce the one-session plans and ABI proof.
    Plan(PairedPlanError),
    /// The complete TASTy output could not be encoded.
    TastyPickle(PickleError),
    /// The produced TASTy bytes failed pinned 3.9 validation.
    TastyFile(TastyFileError),
    /// The linked JVM class could not be emitted.
    Jvm(JvmCodegenError),
    /// The produced JVM bytes failed class-file decoding.
    ClassFile(ClassFileError),
    /// A class-file name or member reference did not resolve.
    ClassFileReference(PoolRefError),
    /// The pair failed its source or byte-level contract.
    Contract(JvmTastyContractError),
    /// An emitted artifact disagreed with the canonical paired plan.
    ArtifactMismatch(&'static str),
}

impl fmt::Display for PairedArtifactError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot emit a validated JVM/TASTy pair: {self:?}")
    }
}

impl Error for PairedArtifactError {}

/// An owned `.class`/`.tasty` pair whose source plans and binary link agree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairedJvmTastyArtifacts {
    class: SymbolId,
    source_id: SourceId,
    source_member_order: Vec<SymbolId>,
    classfile_path: String,
    classfile_bytes: Vec<u8>,
    tasty_path: String,
    tasty_bytes: Vec<u8>,
    tasty_link_id: TastyLinkId,
}

impl PairedJvmTastyArtifacts {
    /// Canonical source class identity used by both producer plans.
    pub const fn class(&self) -> SymbolId {
        self.class
    }

    /// Source identity of the single session used to build both artifacts.
    pub const fn source_id(&self) -> SourceId {
        self.source_id
    }

    /// Canonical field and method symbols in source declaration order.
    pub fn source_member_order(&self) -> &[SymbolId] {
        &self.source_member_order
    }

    /// Package-qualified relative JVM artifact path.
    pub fn classfile_path(&self) -> &str {
        &self.classfile_path
    }

    /// Complete encoded JVM class-file bytes.
    pub fn classfile_bytes(&self) -> &[u8] {
        &self.classfile_bytes
    }

    /// Package-qualified relative TASTy artifact path.
    pub fn tasty_path(&self) -> &str {
        &self.tasty_path
    }

    /// Complete encoded TASTy bytes.
    pub fn tasty_bytes(&self) -> &[u8] {
        &self.tasty_bytes
    }

    /// Exact TASTy header identifier mirrored in the class-level `TASTY` link.
    pub const fn tasty_link_id(&self) -> TastyLinkId {
        self.tasty_link_id
    }
}

/// Complete immutable artifact batch emitted from one frontend session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PairedJvmTastyBatchArtifacts {
    source_id: SourceId,
    classes: Vec<PairedJvmTastyArtifacts>,
}

impl PairedJvmTastyBatchArtifacts {
    /// Source identity shared by all class artifacts in the batch.
    pub const fn source_id(&self) -> SourceId {
        self.source_id
    }

    /// Complete class/TASTy pairs in canonical source declaration order.
    pub fn classes(&self) -> &[PairedJvmTastyArtifacts] {
        &self.classes
    }
}

/// Failures while emitting and validating a complete JVM/TASTy source batch.
#[derive(Debug)]
pub enum PairedBatchArtifactError {
    /// The source could not produce the one-session plans and ABI proof.
    Plan(PairedPlanError),
    /// Batch provenance or whole-batch artifact validation failed.
    Contract(JvmTastyContractError),
    /// One class failed before a complete batch could be returned.
    ClassArtifact {
        /// Zero-based class index in the ordered planning batch.
        class_index: usize,
        /// Class symbol submitted to this planning operation.
        class: SymbolId,
        /// Underlying typed failure reported by the delegated compiler phase.
        error: Box<PairedArtifactError>,
    },
}

impl fmt::Display for PairedBatchArtifactError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot emit a validated JVM/TASTy batch: {self:?}")
    }
}

impl Error for PairedBatchArtifactError {}

/// Parse, name and type once, encode both producer outputs, and validate the
/// exact class-file/TASTy pair before returning owned bytes.
///
/// This is intentionally limited to the source forms accepted by
/// [`with_paired_jvm_tasty_class_plan`]. It does not write files or provide a
/// general source compiler API.
pub fn emit_paired_jvm_tasty_class(
    source_text: &str,
    source_name: &str,
    source_id: SourceId,
) -> Result<PairedJvmTastyArtifacts, PairedArtifactError> {
    with_paired_jvm_tasty_class_plan(source_text, source_name, source_id, |plan| {
        emit_validated_pair(ValidatedPairInput {
            jvm_unit: plan.jvm_unit,
            class: plan.class,
            source_id: plan.source_id,
            source_member_order: plan.source_member_order,
            classfile_path: plan.classfile_path,
            tasty_path: plan.tasty_path,
            tasty_plan: plan.tasty_plan,
            compatibility: &plan.compatibility,
        })
    })
    .map_err(PairedArtifactError::Plan)?
}

/// Emit every class and its source-defined TASTy sidecar from one shared
/// frontend session. No class artifacts escape unless the complete batch has
/// passed semantic and byte-level validation.
///
/// Ordinary Int/Boolean/Long/Float/Double local values and variables retain the
/// same bounded body support as the one-class producer, including existing
/// primitive pattern binders with their original case scopes. Reference locals still
/// require their existing dedicated constructor-flow receipts. Direct calls to a
/// unique public sibling method with one empty parameter clause support exact
/// Int/Boolean/Long/Float/Double/Unit results. The receiver is the sole reference
/// formal or a private immutable unary constructor-injected reference field;
/// existing transparent parentheses and unused primitive formals on field
/// callers are supported. Nested sibling calls and value discards retain their
/// existing rejection. This function returns bytes in source class order and
/// does not write files.
///
/// ```
/// use dotty::{core::SourceId, jvm_tasty_artifacts::emit_paired_jvm_tasty_batch};
/// let source = "package example;class Provider {def get(): Double = -0.0};\
///     class Client {def read(target: Provider): Double = target.get()}";
/// let output = emit_paired_jvm_tasty_batch(source, "Results.scala", SourceId::from_index(2))?;
/// assert_eq!(output.classes()[1].classfile_path(), "example/Client.class");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// Direct sibling calls also support one or two Int/Boolean/Long/Float/Double
/// arguments, each a literal, direct caller formal, private current-this primitive
/// field read, or canonical Int arithmetic/bitwise conjunction (+, -, *, /, %, &) over Int
/// literal/formal/field leaves, or Boolean !, &, |, ^, && and || trees over Boolean
/// literal/formal/field leaves. Int <, <=, >, >=, ==, != and Boolean ==, != may
/// compose with these trees, preserving short-circuit RHS evaluation and exception
/// order, with any of those results
/// or Unit. Actual argument order and repeated occurrences are preserved. With
/// one reference receiver formal, unary calls permit zero or one primitive caller
/// formal; binary calls permit zero through two, in any source order. Field
/// receivers retain unused primitive formals. The call must be the exact typed
/// method-body root, including transparent source parentheses. Parentheses
/// around or within computed Int/Boolean arguments are supported. Nested
/// leaf parentheses also work for all five primitive families: retain each
/// source binding/identity and charge depth/items before validating the canonical
/// literal/formal/current-this field once. No typed/TASTy wrapper or extra JVM
/// code/local/frame is introduced. Local/converted operands, other computed
/// expressions and new nested sibling
/// calls remain excluded. Literal values, singleton types and encoded
/// constant pushes retain exact bits, including the sign of floating zero.
///
/// ```
/// use dotty::core::SourceId;
/// use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;
/// let source = "package example; class Sink {def accept(value: Boolean): Boolean = value};
///     class Client {def send(x: Int,target: Sink): Boolean = target.accept((x + 1) >= 7)}";
/// let pairs = emit_paired_jvm_tasty_batch(source, "Compare.scala", SourceId::from_index(4))?;
/// assert_eq!(pairs.classes().len(), 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// ```
/// use dotty::core::SourceId;
/// use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;
/// let source = "package example; class Sink {def accept(value: Boolean): Boolean = value};
///     class Client {def send(x: Int,target: Sink): Boolean = target.accept(x != 0 && 100 / x > 7)}";
/// let pairs = emit_paired_jvm_tasty_batch(source, "ShortCircuit.scala", SourceId::from_index(5))?;
/// assert_eq!(pairs.classes().len(), 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// Conditional arguments may produce any of the five exact primitive categories,
/// with bounded conditions/branches and nested If values. Exact unqualified
/// primitive ascriptions may wrap arguments or their supported operands, including
/// nested wrappers and condition/branch values. Every wrapper is retained as TYPED
/// without conversion instructions or extra stack usage. Int masks retain eager
/// operand evaluation and canonical Int identity, including in conditions. Both arms preserve
/// the callee's canonical category; widening, boxing, local returns and general
/// Block/local/nested-call arguments and other Match shapes remain excluded.
/// Boolean match arguments retain opposite unguarded literals, or ordered literal
/// prefixes with optional guards and a final unguarded plain wildcard. Int/Long/Float/Double selectors admit
/// ordered exact same-family numeric literal or nested literal-alternative cases with optional Boolean guards,
/// and a final unguarded plain wildcard. Repeated literals retain source order.
/// All alternative hits enter one guard/body; a false guard skips the entire case.
/// Bounded selectors, guards and bodies may contain nested supported primitive-selector matches.
/// A guard runs only on a pattern hit; mismatch and false-guard edges reach the
/// next case, including a repeated literal. Selected bodies share one result join.
/// TASTy retains original patterns/order/guards and nested ALTERNATIVE nodes.
/// Parentheses within alternative patterns retain their source bindings. The JVM audit
/// checks all signed Int bits and push widths, selector slots, branches/joins and
/// stack/local bounds. Long selectors preserve all 64 bits with lcmp and reserve
/// two local slots; their stack-map entries omit the continuation Top slot.
/// Float/Double selectors use fstore/fload or dstore/dload and fcmpl/dcmpl with
/// one/two local slots and two/four comparison stack slots. Finite literal patterns
/// preserve raw bits in validation/TASTy. Runtime equality equates signed zeros;
/// NaN matches only the final wildcard. Floating operators, conversions and
/// non-finite patterns remain excluded.
/// Numeric matches without a wildcard, guarded final
/// wildcards, binders, other typed patterns remain excluded.
/// A final unguarded same-family `_: Int`, `_: Boolean`, `_: Long`, `_: Float` or
/// `_: Double` may replace the plain wildcard, including as the only case. Its
/// selector still evaluates and stores once even when unused. Pattern TYPED and
/// its genuine source/type-tree/wildcard bindings remain in TASTy; no runtime type
/// test, cast, boxing or conversion is emitted. Guarded same-family typed wildcards
/// may precede the final case and mix with literal/alternative prefixes. A false
/// guard continues at the next case; a selected body skips all remaining guards.
/// Guard-only prefixes have no literal comparison or selector reload. Boolean
/// coverage counts only unguarded literals. Plain wildcard prefixes
/// `case _ if condition => body` also work for all five primitive selector families,
/// retaining their original canonical pattern types and source bindings. Their
/// guards promise no coverage and add no selector reload or literal comparison.
/// Boolean literal alternatives also work, preserving nested groups, duplicates,
/// optional guards and genuine source bindings. Hits enter one shared guard/body;
/// false guards skip the whole case. Only unguarded literals count towards coverage.
/// A final unguarded alternative may close proved Boolean coverage, including as
/// a single exhaustive case. The selector still evaluates/stores once; proved
/// closing alternatives add no pattern comparisons or match-branch frames. Numeric
/// alternatives retain their final-fallback rule.
/// A single unguarded plain wildcard also works for the five primitive selector
/// families. Its original IDENT pattern, canonical type and genuine bindings are
/// authenticated; no TYPED wrapper or binder is manufactured. The selector still
/// evaluates/stores once, preserving exceptions and argument order even when
/// unused. The match adds no test, conversion or branch frame; its children keep
/// their own control flow/frames. Guarded sole cases remain excluded.
/// Parentheses around supported primitive patterns are transparent, including
/// nested literal and plain wildcard wrappers. Every source wrapper retains its
/// genuine binding to the canonical typed pattern and consumes depth/item budget.
/// TASTy keeps the underlying pattern; no JVM instruction, temporary or frame is
/// introduced. Existing typed/alternative wrappers retain their rules, including
/// guards, source order and exhaustiveness.
/// Empty-statements block values also work, including nested genuine wrappers
/// around existing primitive operands. Preserve original BLOCK/result edges and
/// exact source/typed bindings; the wrapper adds no instruction, temporary or
/// frame. Its child retains evaluation order, exceptions, stack/local bounds and
/// control flow. Every wrapper consumes node/depth budget, including in TASTy
/// projection. Statements, declarations, assignments, returns and new nested calls
/// remain excluded. Empty source blocks elided by expected-Boolean completion
/// also work in supported conditions, guards and Boolean operands. Authenticate
/// each wrapper's binding/span and charge source depth/items before following its
/// result to the same canonical typed root. Preserve any genuine typed BLOCK;
/// no additional typed or TASTy block is manufactured. JVM code/frames stay equal
/// to the corresponding unwrapped condition.
/// Empty numeric source blocks elided by expected-value completion also work
/// around existing Int/Long/Float/Double leaves, including nested primitive
/// ascriptions in bounded sibling-call operands. Authenticate each wrapper and
/// consume source depth/items before validating the canonical expression once.
/// Preserve genuine typed BLOCKs; aliases add no typed/TASTy node, JVM
/// instruction, local or frame. Statements and new computed-operand shapes
/// retain their restrictions.
/// Canonical unqualified Int/Boolean/Long/Float/Double/Unit ascriptions also work
/// around the whole result of an existing zero/one/two-argument sibling call.
/// Preserve every original TYPED/TypeTree and the same Apply/receiver/argument
/// identities. Only the method's genuine TYPED result edges are followed;
/// Blocks, branches, locals, returns and arguments gain no new call positions.
/// Wrappers consume depth/items in validation and the encoded-code audit;
/// code, bounds and frames stay unchanged. Unit requires a void callee and
/// adds no result adaptation. Other type syntax/receiver/operand restrictions
/// remain in force.
/// Unguarded wildcard prefixes, typed/wildcard alternatives, guarded final cases, qualified/aliased
/// pattern types remain excluded.
///
/// ```
/// use dotty::core::SourceId;
/// use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;
/// let source = "package example; class Sink {def accept(value: Int): Int = value};
///     class Client {
///       def send(divisor: Int,target: Sink): Int =
///         ((target.accept(({{divisor}}:Int)):Int):Int)}";
/// let pairs = emit_paired_jvm_tasty_batch(source, "Choice.scala", SourceId::from_index(6))?;
/// assert_eq!(pairs.classes().len(), 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// Injected receivers can coexist with literal-initialized primitive fields;
/// other companion initializer shapes remain unsupported for that receiver.
///
/// ```
/// use dotty::{core::SourceId, jvm_tasty_artifacts::emit_paired_jvm_tasty_batch};
/// let source = "package example;class Provider {def echo(value: Long): Long = value};\
///     class Client {def read(target: Provider, value: Long): Long = target.echo(value)}";
/// let output = emit_paired_jvm_tasty_batch(source, "Unary.scala", SourceId::from_index(3))?;
/// assert_eq!(output.classes()[1].classfile_path(), "example/Client.class");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// ```
/// use dotty::{core::SourceId, jvm_tasty_artifacts::emit_paired_jvm_tasty_batch};
/// let source = "package example;class Provider {def pick(left: Int, right: Long): Long = right};\
///     class Client {def read(left: Int, target: Provider, right: Long): Long = target.pick(left,right)}";
/// let output = emit_paired_jvm_tasty_batch(source, "Binary.scala", SourceId::from_index(4))?;
/// assert_eq!(output.classes().len(), 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// ```
/// use dotty::{core::SourceId, jvm_tasty_artifacts::emit_paired_jvm_tasty_batch};
/// let source = "package example;class Provider {def pick(left: Int, right: Long): Long = right};\
///     class Client {def read(left: Int, target: Provider): Long = target.pick(left,4294967297L)}";
/// let output = emit_paired_jvm_tasty_batch(source, "Literals.scala", SourceId::from_index(5))?;
/// assert_eq!(output.classes().len(), 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// ```
/// use dotty::{core::SourceId, jvm_tasty_artifacts::emit_paired_jvm_tasty_batch};
/// let source = "package example;class Provider {def pick(left: Long, right: Int): Int = right};\
///     class Client {def read(x: Int, target: Provider): Int = target.pick(4294967297L,(x+3)*(x-2))}";
/// let output = emit_paired_jvm_tasty_batch(source, "Arithmetic.scala", SourceId::from_index(6))?;
/// assert_eq!(output.classes().len(), 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// ```
/// use dotty::{core::SourceId, jvm_tasty_artifacts::emit_paired_jvm_tasty_batch};
/// let source = "package example;class Provider {def pick(left: Long, right: Int): Int = right};\
///     class Client {private val wide: Long = 4294967297L;private var seed: Int = 7;\
///     def read(x: Int, target: Provider): Int = target.pick(this.wide,seed+x)}";
/// let output = emit_paired_jvm_tasty_batch(source, "Fields.scala", SourceId::from_index(7))?;
/// assert_eq!(output.classes().len(), 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// ```
/// use dotty::{core::SourceId, jvm_tasty_artifacts::emit_paired_jvm_tasty_batch};
/// let source = "package example;class Provider {def pick(left: Long, right: Boolean): Boolean = right};\
///     class Client {private val wide: Long = 4294967297L;private var flag: Boolean = true;\
///     def read(enabled: Boolean, target: Provider): Boolean = target.pick(wide,!(enabled & this.flag))}";
/// let output = emit_paired_jvm_tasty_batch(source, "Boolean.scala", SourceId::from_index(8))?;
/// assert_eq!(output.classes().len(), 2);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
///
/// ```
/// use dotty::core::SourceId;
/// use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;
///
/// let source = "package example;class Worker {\
///     def echo(x: Long): Long = x match {\
///         case value: Long => {val saved: Long = value;saved}\
///     }\
/// };class Control {def ready(): Boolean = true}";
/// let batch = emit_paired_jvm_tasty_batch(source, "Workers.scala", SourceId::from_index(1))?;
/// assert_eq!(batch.classes().len(), 2);
/// assert_eq!(batch.classes()[0].classfile_path(), "example/Worker.class");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn emit_paired_jvm_tasty_batch(
    source_text: &str,
    source_name: &str,
    source_id: SourceId,
) -> Result<PairedJvmTastyBatchArtifacts, PairedBatchArtifactError> {
    with_paired_jvm_tasty_batch_plan(source_text, source_name, source_id, |plan| {
        let tasty_plans = plan
            .classes
            .iter()
            .map(|class| class.tasty_plan)
            .collect::<Vec<_>>();
        let validated_batch = validate_jvm_tasty_batch(plan.jvm_unit, &tasty_plans)
            .map_err(PairedBatchArtifactError::Contract)?;

        // Pickle and validate every sidecar first so no classfile is emitted
        // until the complete TASTy half of the batch exists with its producer
        // UUIDs available for the corresponding links.
        let tasty_outputs = plan
            .classes
            .iter()
            .enumerate()
            .map(|(class_index, class)| {
                emit_tasty_output(class.tasty_plan, &class.tasty_path).map_err(|error| {
                    PairedBatchArtifactError::ClassArtifact {
                        class_index,
                        class: class.class,
                        error: Box::new(error),
                    }
                })
            })
            .collect::<Result<Vec<_>, _>>()?;

        let mut classes = Vec::with_capacity(plan.classes.len());
        for (class_index, (class, tasty_output)) in
            plan.classes.iter().zip(tasty_outputs).enumerate()
        {
            let artifacts = emit_classfile_for_pair(
                ValidatedPairInput {
                    jvm_unit: plan.jvm_unit,
                    class: class.class,
                    source_id: plan.source_id,
                    source_member_order: class.source_member_order.clone(),
                    classfile_path: class.classfile_path.clone(),
                    tasty_path: class.tasty_path.clone(),
                    tasty_plan: class.tasty_plan,
                    compatibility: class.compatibility,
                },
                tasty_output,
            )
            .map_err(|error| PairedBatchArtifactError::ClassArtifact {
                class_index,
                class: class.class,
                error: Box::new(error),
            })?;
            classes.push(artifacts);
        }

        let owned_artifacts = JvmTastyBatchArtifacts {
            classfiles: classes
                .iter()
                .map(|class| JvmTastyClassFileArtifact {
                    classfile_path: class.classfile_path.clone(),
                    classfile_bytes: class.classfile_bytes.clone(),
                })
                .collect(),
            sidecars: classes
                .iter()
                .map(|class| JvmTastySidecarArtifact {
                    tasty_path: class.tasty_path.clone(),
                    tasty_bytes: class.tasty_bytes.clone(),
                })
                .collect(),
        };
        validate_jvm_tasty_batch_artifacts(&validated_batch, owned_artifacts)
            .map_err(PairedBatchArtifactError::Contract)?;

        Ok(PairedJvmTastyBatchArtifacts { source_id, classes })
    })
    .map_err(PairedBatchArtifactError::Plan)?
}

struct ValidatedPairInput<'session> {
    jvm_unit: &'session dotty_jvm::JvmCompilationUnit<'session>,
    class: SymbolId,
    source_id: SourceId,
    source_member_order: Vec<SymbolId>,
    classfile_path: String,
    tasty_path: String,
    tasty_plan: &'session ValidatedClassStatePlan<'session, 'session>,
    compatibility: &'session ValidatedJvmTastyClass<'session, 'session, 'session, 'session>,
}

struct ValidatedTastyOutput {
    bytes: Vec<u8>,
    link_id: TastyLinkId,
}

fn emit_validated_pair<'session>(
    input: ValidatedPairInput<'session>,
) -> Result<PairedJvmTastyArtifacts, PairedArtifactError> {
    let ValidatedPairInput {
        jvm_unit,
        class,
        source_id,
        source_member_order,
        classfile_path,
        tasty_path,
        tasty_plan,
        compatibility,
    } = input;
    let tasty_output = emit_tasty_output(tasty_plan, &tasty_path)?;
    emit_classfile_for_pair(
        ValidatedPairInput {
            jvm_unit,
            class,
            source_id,
            source_member_order,
            classfile_path,
            tasty_path,
            tasty_plan,
            compatibility,
        },
        tasty_output,
    )
}

fn emit_tasty_output(
    tasty_plan: &ValidatedClassStatePlan<'_, '_>,
    tasty_path: &str,
) -> Result<ValidatedTastyOutput, PairedArtifactError> {
    let tasty = tasty_plan
        .pickle()
        .map_err(PairedArtifactError::TastyPickle)?;
    if tasty.intended_tasty_path() != tasty_path {
        return Err(PairedArtifactError::ArtifactMismatch(
            "TASTy producer path differs from the paired plan",
        ));
    }

    let tasty_file = TastyFile::parse_and_validate_scala_3_9(tasty.bytes())
        .map_err(PairedArtifactError::TastyFile)?;
    if (
        tasty_file.header().major_version,
        tasty_file.header().minor_version,
    ) != (28, 9)
        || tasty_file.header().experimental_version != 0
    {
        return Err(PairedArtifactError::ArtifactMismatch(
            "TASTy producer did not emit format 28.9.0",
        ));
    }
    let tasty_link_id = TastyLinkId::from_bytes(tasty_file.header().uuid);
    Ok(ValidatedTastyOutput {
        bytes: tasty.bytes().to_vec(),
        link_id: tasty_link_id,
    })
}

fn emit_classfile_for_pair<'session>(
    input: ValidatedPairInput<'session>,
    tasty_output: ValidatedTastyOutput,
) -> Result<PairedJvmTastyArtifacts, PairedArtifactError> {
    let ValidatedPairInput {
        jvm_unit,
        class,
        source_id,
        source_member_order,
        classfile_path,
        tasty_path,
        tasty_plan,
        compatibility,
    } = input;
    let ValidatedTastyOutput {
        bytes: tasty_bytes,
        link_id: tasty_link_id,
    } = tasty_output;

    let generated: GeneratedClass = emit_class_with_tasty_link(
        jvm_unit,
        class,
        tasty_plan.plan().definitions,
        tasty_link_id,
    )
    .map_err(PairedArtifactError::Jvm)?;
    let expected_classfile_path = format!("{}.class", compatibility.internal_name());
    if generated.internal_name() != compatibility.internal_name()
        || classfile_path != expected_classfile_path
    {
        return Err(PairedArtifactError::ArtifactMismatch(
            "JVM producer path differs from the paired source identity",
        ));
    }

    let mut reader = ClassFileReader::new(generated.bytes());
    let class_file = ClassFile::decode(&mut reader).map_err(PairedArtifactError::ClassFile)?;
    if !reader.is_at_end() {
        return Err(PairedArtifactError::ArtifactMismatch(
            "JVM class-file decoder left trailing bytes",
        ));
    }
    class_file
        .validate_references()
        .map_err(PairedArtifactError::ClassFileReference)?;
    if class_file.version.major != 65 || class_file.version.minor != 0 {
        return Err(PairedArtifactError::ArtifactMismatch(
            "JVM producer did not emit class-file version 65.0",
        ));
    }
    let internal_name = class_file
        .constant_pool
        .class_name(class_file.this_class)
        .map_err(PairedArtifactError::ClassFileReference)?;
    if internal_name != compatibility.internal_name() {
        return Err(PairedArtifactError::ArtifactMismatch(
            "decoded JVM class name differs from the paired source identity",
        ));
    }
    let metadata = compatibility.jvm_metadata();
    if class_file.access_flags != metadata.identity().access_flags() {
        return Err(PairedArtifactError::ArtifactMismatch(
            "decoded JVM class flags differ from the checked source ABI",
        ));
    }
    let expected_parent = metadata
        .superclass()
        .ok_or(PairedArtifactError::ArtifactMismatch(
            "checked JVM ABI has no direct parent",
        ))?
        .parent_internal_name();
    let actual_parent = class_file
        .super_class
        .map(|index| {
            class_file
                .constant_pool
                .class_name(index)
                .map_err(PairedArtifactError::ClassFileReference)
        })
        .transpose()?;
    if actual_parent != Some(expected_parent) {
        return Err(PairedArtifactError::ArtifactMismatch(
            "decoded JVM superclass differs from the checked source ABI",
        ));
    }
    validate_classfile_tasty_link(&class_file, &tasty_bytes)
        .map_err(PairedArtifactError::Contract)?;
    validate_decoded_members(&class_file, compatibility)
        .map_err(PairedArtifactError::ArtifactMismatch)?;

    Ok(PairedJvmTastyArtifacts {
        class,
        source_id,
        source_member_order,
        classfile_path,
        classfile_bytes: generated.into_bytes(),
        tasty_path,
        tasty_bytes,
        tasty_link_id,
    })
}

fn validate_decoded_members(
    class_file: &ClassFile<'_>,
    proof: &dotty_jvm_tasty_contract::ValidatedJvmTastyClass<'_, '_, '_, '_>,
) -> Result<(), &'static str> {
    let metadata = proof.jvm_metadata();
    let mut expected_fields = metadata
        .fields()
        .iter()
        .map(|field| {
            (
                field.name().to_owned(),
                field.descriptor().to_owned(),
                field.access_flags().0,
            )
        })
        .chain(metadata.accessors().iter().map(|field| {
            (
                field.field_name().to_owned(),
                field.field_descriptor().to_owned(),
                field.field_access_flags().0,
            )
        }))
        .collect::<Vec<_>>();
    let mut actual_fields = class_file
        .fields
        .iter()
        .map(|field| {
            Ok((
                class_file
                    .constant_pool
                    .utf8(field.name_index)
                    .map_err(|_| "decoded JVM field name does not resolve")?
                    .to_owned(),
                class_file
                    .constant_pool
                    .utf8(field.descriptor_index)
                    .map_err(|_| "decoded JVM field descriptor does not resolve")?
                    .to_owned(),
                field.access_flags.0,
            ))
        })
        .collect::<Result<Vec<_>, &'static str>>()?;
    expected_fields.sort();
    actual_fields.sort();
    if actual_fields != expected_fields {
        return Err("decoded JVM fields differ from the checked source ABI");
    }

    let constructor = metadata
        .constructor()
        .ok_or("checked source ABI has no primary constructor")?;
    let mut expected_methods = vec![(
        "<init>".to_owned(),
        constructor.descriptor().as_str().to_owned(),
        constructor.access_flags().0,
    )];
    expected_methods.extend(
        metadata
            .accessors()
            .iter()
            .flat_map(|accessor| {
                std::iter::once((
                    accessor.getter().name().to_owned(),
                    accessor.getter().descriptor().as_str().to_owned(),
                    accessor.getter().access_flags().0,
                ))
                .chain(accessor.setter().map(|setter| {
                    (
                        setter.name().to_owned(),
                        setter.descriptor().as_str().to_owned(),
                        setter.access_flags().0,
                    )
                }))
            })
            .chain(metadata.methods().iter().map(|method| {
                (
                    method.name().to_owned(),
                    method.descriptor().as_str().to_owned(),
                    method.access_flags().0,
                )
            })),
    );
    let mut actual_methods = class_file
        .methods
        .iter()
        .map(|method| {
            Ok((
                class_file
                    .constant_pool
                    .utf8(method.name_index)
                    .map_err(|_| "decoded JVM method name does not resolve")?
                    .to_owned(),
                class_file
                    .constant_pool
                    .utf8(method.descriptor_index)
                    .map_err(|_| "decoded JVM method descriptor does not resolve")?
                    .to_owned(),
                method.access_flags.0,
            ))
        })
        .collect::<Result<Vec<_>, &'static str>>()?;
    expected_methods.sort();
    actual_methods.sort();
    if actual_methods != expected_methods {
        return Err("decoded JVM methods differ from the checked source ABI");
    }
    Ok(())
}

#[cfg(test)]
mod batch_artifact_regressions {
    use super::*;
    use dotty_classfile::attribute::Attribute;
    use dotty_classfile::class_file::ClassFile;
    use dotty_classfile::reader::Reader;
    use dotty_core::SourceId;
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;
    use std::time::{SystemTime, UNIX_EPOCH};

    const NESTED_SOURCE: &str = include_str!(
        "../tests/fixtures/jvm_tasty_nested_constructor_calls/NestedConstructorCalls.scala"
    );
    const REFERENCE_LOCAL_SOURCE: &str = include_str!(
        "../tests/fixtures/jvm_tasty_reference_local_constructor_flows/CounterOwnerFactory.scala"
    );
    const TWO_LOCAL_SOURCE: &str =
        include_str!("../tests/fixtures/jvm_tasty_two_immutable_reference_locals/TwoLocals.scala");

    #[test]
    fn nested_batch_rejects_corrupted_constructor_methodref_and_max_stack() {
        with_paired_jvm_tasty_batch_plan(
            NESTED_SOURCE,
            "NestedConstructorCalls.scala",
            SourceId::from_index(18183),
            |plan| {
                let tasty_plans = plan
                    .classes
                    .iter()
                    .map(|class| class.tasty_plan)
                    .collect::<Vec<_>>();
                let validated_batch =
                    validate_jvm_tasty_batch(plan.jvm_unit, &tasty_plans).unwrap();
                let mut class_artifacts = Vec::new();
                for class in plan.classes {
                    let tasty_output =
                        emit_tasty_output(class.tasty_plan, &class.tasty_path).unwrap();
                    class_artifacts.push(
                        emit_classfile_for_pair(
                            ValidatedPairInput {
                                jvm_unit: plan.jvm_unit,
                                class: class.class,
                                source_id: plan.source_id,
                                source_member_order: class.source_member_order.clone(),
                                classfile_path: class.classfile_path.clone(),
                                tasty_path: class.tasty_path.clone(),
                                tasty_plan: class.tasty_plan,
                                compatibility: class.compatibility,
                            },
                            tasty_output,
                        )
                        .unwrap(),
                    );
                }
                let artifacts = JvmTastyBatchArtifacts {
                    classfiles: class_artifacts
                        .iter()
                        .map(|class| JvmTastyClassFileArtifact {
                            classfile_path: class.classfile_path.clone(),
                            classfile_bytes: class.classfile_bytes.clone(),
                        })
                        .collect(),
                    sidecars: class_artifacts
                        .iter()
                        .map(|class| JvmTastySidecarArtifact {
                            tasty_path: class.tasty_path.clone(),
                            tasty_bytes: class.tasty_bytes.clone(),
                        })
                        .collect(),
                };
                let factory_index = artifacts
                    .classfiles
                    .iter()
                    .position(|class| class.classfile_path.ends_with("CounterOwnerFactory.class"))
                    .unwrap();
                let (original_code, code_position) = {
                    let factory = &artifacts.classfiles[factory_index];
                    let mut reader = Reader::new(&factory.classfile_bytes);
                    let decoded = ClassFile::decode(&mut reader).unwrap();
                    let create = decoded
                        .methods
                        .iter()
                        .find(|method| {
                            decoded.constant_pool.utf8(method.name_index).unwrap() == "create"
                        })
                        .unwrap();
                    let [dotty_classfile::attribute::Attribute::Code(code)] =
                        create.attributes.as_slice()
                    else {
                        panic!("Factory.create has one Code attribute");
                    };
                    let original_code = code.code.to_vec();
                    let code_position = factory
                        .classfile_bytes
                        .windows(original_code.len())
                        .position(|window| window == original_code)
                        .expect("Factory.create code occurs in encoded class bytes");
                    (original_code, code_position)
                };
                for corruption in ["constructor Methodref", "max_stack"] {
                    let mut corrupted_artifacts = artifacts.clone();
                    let factory = &mut corrupted_artifacts.classfiles[factory_index];
                    if corruption == "constructor Methodref" {
                        let mut corrupted_code = original_code.clone();
                        corrupted_code[10..12].copy_from_slice(&original_code[13..15]);
                        factory.classfile_bytes[code_position..code_position + original_code.len()]
                            .copy_from_slice(&corrupted_code);
                    } else {
                        // Code attributes put max_stack eight bytes before
                        // code[0]: max_locals (2) and code_length (4) intervene.
                        assert_eq!(
                            &factory.classfile_bytes[code_position - 8..code_position - 6],
                            &[0, 5]
                        );
                        factory.classfile_bytes[code_position - 8..code_position - 6]
                            .copy_from_slice(&[0, 0]);
                    }
                    let error =
                        validate_jvm_tasty_batch_artifacts(&validated_batch, corrupted_artifacts)
                            .unwrap_err();
                    assert!(
                        matches!(
                            error,
                            JvmTastyContractError::BatchArtifact {
                                class_index: 2,
                                phase: "cross-class invocation",
                                ..
                            }
                        ),
                        "corruption {corruption} must be rejected by the cross-class validator"
                    );
                }
                Ok::<_, JvmTastyContractError>(())
            },
        )
        .unwrap()
        .unwrap();
    }

    #[test]
    fn two_local_batch_rejects_seed_slot_allocation_constructor_and_bound_mutations() {
        with_paired_jvm_tasty_batch_plan(
            TWO_LOCAL_SOURCE,
            "TwoLocals.scala",
            SourceId::from_index(21280),
            |plan| {
                let tasty_plans = plan
                    .classes
                    .iter()
                    .map(|class| class.tasty_plan)
                    .collect::<Vec<_>>();
                let validated_batch =
                    validate_jvm_tasty_batch(plan.jvm_unit, &tasty_plans).unwrap();
                let mut class_artifacts = Vec::new();
                for class in plan.classes {
                    let tasty_output =
                        emit_tasty_output(class.tasty_plan, &class.tasty_path).unwrap();
                    class_artifacts.push(
                        emit_classfile_for_pair(
                            ValidatedPairInput {
                                jvm_unit: plan.jvm_unit,
                                class: class.class,
                                source_id: plan.source_id,
                                source_member_order: class.source_member_order.clone(),
                                classfile_path: class.classfile_path.clone(),
                                tasty_path: class.tasty_path.clone(),
                                tasty_plan: class.tasty_plan,
                                compatibility: class.compatibility,
                            },
                            tasty_output,
                        )
                        .unwrap(),
                    );
                }
                let artifacts = JvmTastyBatchArtifacts {
                    classfiles: class_artifacts
                        .iter()
                        .map(|class| JvmTastyClassFileArtifact {
                            classfile_path: class.classfile_path.clone(),
                            classfile_bytes: class.classfile_bytes.clone(),
                        })
                        .collect(),
                    sidecars: class_artifacts
                        .iter()
                        .map(|class| JvmTastySidecarArtifact {
                            tasty_path: class.tasty_path.clone(),
                            tasty_bytes: class.tasty_bytes.clone(),
                        })
                        .collect(),
                };
                let factory_index = artifacts
                    .classfiles
                    .iter()
                    .position(|class| class.classfile_path.ends_with("PairFactory.class"))
                    .unwrap();
                let (original_code, code_position) = {
                    let factory = &artifacts.classfiles[factory_index];
                    let mut reader = Reader::new(&factory.classfile_bytes);
                    let decoded = ClassFile::decode(&mut reader).unwrap();
                    let create = decoded
                        .methods
                        .iter()
                        .find(|method| {
                            decoded.constant_pool.utf8(method.name_index).unwrap() == "create"
                        })
                        .unwrap();
                    let [Attribute::Code(code)] = create.attributes.as_slice() else {
                        panic!("PairFactory.create has one Code attribute");
                    };
                    assert_eq!(code.max_stack, 4);
                    assert_eq!(code.max_locals, 5);
                    assert_eq!(
                        &code.code[0..9],
                        &[0xbb, 0, 12, 0x59, 0x1b, 0xb7, 0, 15, 0x4e]
                    );
                    assert_eq!(
                        &code.code[9..19],
                        &[0xbb, 0, 12, 0x59, 0x1c, 0xb7, 0, 15, 0x3a, 4]
                    );
                    assert_eq!(
                        &code.code[19..],
                        &[0xbb, 0, 17, 0x59, 0x2d, 0x19, 4, 0xb7, 0, 20, 0xb0]
                    );
                    let code = code.code.to_vec();
                    let code_position = factory
                        .classfile_bytes
                        .windows(code.len())
                        .position(|window| window == code)
                        .expect("create's original bytecode occurs in PairFactory.class");
                    (code, code_position)
                };
                for mutation in [
                    "second seed source slot",
                    "second initialized store slot",
                    "second Pair load slot",
                    "second allocation owner",
                    "Pair constructor owner and descriptor",
                    "max_stack",
                    "max_locals",
                ] {
                    let mut corrupted = artifacts.clone();
                    let classfile = &mut corrupted.classfiles[factory_index].classfile_bytes;
                    match mutation {
                        "second seed source slot" => classfile[code_position + 13] = 0x1b,
                        "second initialized store slot" => classfile[code_position + 18] = 3,
                        "second Pair load slot" => classfile[code_position + 25] = 3,
                        "second allocation owner" => {
                            classfile[code_position + 10..code_position + 12]
                                .copy_from_slice(&original_code[20..22]);
                        }
                        "Pair constructor owner and descriptor" => {
                            classfile[code_position + 27..code_position + 29]
                                .copy_from_slice(&original_code[14..16]);
                        }
                        "max_stack" => {
                            classfile[code_position - 8..code_position - 6].copy_from_slice(&[0, 3])
                        }
                        "max_locals" => {
                            classfile[code_position - 6..code_position - 4].copy_from_slice(&[0, 4])
                        }
                        _ => unreachable!(),
                    }
                    let error = validate_jvm_tasty_batch_artifacts(&validated_batch, corrupted)
                        .expect_err("cross-contract bytecode mutation must fail before acceptance");
                    assert!(
                        matches!(
                            error,
                            JvmTastyContractError::BatchArtifact {
                                class_index: 2,
                                phase: "cross-class invocation",
                                ..
                            }
                        ),
                        "{mutation} fails at the first joint contract stage: {error:?}"
                    );
                }
                Ok::<_, JvmTastyContractError>(())
            },
        )
        .unwrap()
        .unwrap();
    }

    #[test]
    fn reference_local_batch_rejects_wrong_slots_bounds_methodref_and_stackmap() {
        // Keep create's approved straight-line local flow unchanged. The
        // adjacent branch method supplies real StackMapTable metadata in the
        // same class file for an isolated JVM corruption control.
        let source = format!(
            "{REFERENCE_LOCAL_SOURCE}  def frameProbe(flag: Boolean): Int = if flag then 1 else 2\n"
        );
        with_paired_jvm_tasty_batch_plan(
            &source,
            "CounterOwnerFactory.scala",
            SourceId::from_index(18536),
            |plan| {
                let tasty_plans = plan
                    .classes
                    .iter()
                    .map(|class| class.tasty_plan)
                    .collect::<Vec<_>>();
                let validated_batch =
                    validate_jvm_tasty_batch(plan.jvm_unit, &tasty_plans).unwrap();
                let class_artifacts = plan
                    .classes
                    .iter()
                    .map(|class| {
                        let tasty_output =
                            emit_tasty_output(class.tasty_plan, &class.tasty_path).unwrap();
                        emit_classfile_for_pair(
                            ValidatedPairInput {
                                jvm_unit: plan.jvm_unit,
                                class: class.class,
                                source_id: plan.source_id,
                                source_member_order: class.source_member_order.clone(),
                                classfile_path: class.classfile_path.clone(),
                                tasty_path: class.tasty_path.clone(),
                                tasty_plan: class.tasty_plan,
                                compatibility: class.compatibility,
                            },
                            tasty_output,
                        )
                        .unwrap()
                    })
                    .collect::<Vec<_>>();
                let artifacts = JvmTastyBatchArtifacts {
                    classfiles: class_artifacts
                        .iter()
                        .map(|class| JvmTastyClassFileArtifact {
                            classfile_path: class.classfile_path.clone(),
                            classfile_bytes: class.classfile_bytes.clone(),
                        })
                        .collect(),
                    sidecars: class_artifacts
                        .iter()
                        .map(|class| JvmTastySidecarArtifact {
                            tasty_path: class.tasty_path.clone(),
                            tasty_bytes: class.tasty_bytes.clone(),
                        })
                        .collect(),
                };
                let factory_index = artifacts
                    .classfiles
                    .iter()
                    .position(|class| class.classfile_path.ends_with("CounterOwnerFactory.class"))
                    .unwrap();
                let (original_code, code_position, stack_map_position) = {
                    let factory = &artifacts.classfiles[factory_index];
                    let mut reader = Reader::new(&factory.classfile_bytes);
                    let decoded = ClassFile::decode(&mut reader).unwrap();
                    let create = decoded
                        .methods
                        .iter()
                        .find(|method| {
                            decoded.constant_pool.utf8(method.name_index).unwrap() == "create"
                        })
                        .unwrap();
                    let [dotty_classfile::attribute::Attribute::Code(code)] =
                        create.attributes.as_slice()
                    else {
                        panic!("create has one Code attribute");
                    };
                    let code_position =
                        code.code.as_ptr() as usize - factory.classfile_bytes.as_ptr() as usize;
                    let code = code.code.to_vec();
                    assert_eq!(code[5], 0x4d, "counter uses local slot 2");
                    assert_eq!(code[10], 0x2c, "constructor reloads local slot 2");
                    let frame_probe = decoded
                        .methods
                        .iter()
                        .find(|method| {
                            decoded.constant_pool.utf8(method.name_index).unwrap() == "frameProbe"
                        })
                        .expect("the adjacent branch method is emitted");
                    let [Attribute::Code(frame_probe_code)] = frame_probe.attributes.as_slice()
                    else {
                        panic!("frameProbe has one Code attribute");
                    };
                    let stack_map = frame_probe_code
                        .attributes
                        .iter()
                        .find_map(|attribute| match attribute {
                            Attribute::Other(raw)
                                if decoded.constant_pool.utf8(raw.name_index).ok()
                                    == Some("StackMapTable") =>
                            {
                                Some(raw.bytes)
                            }
                            _ => None,
                        })
                        .expect("the branch method has StackMapTable metadata");
                    assert!(stack_map.len() >= 3);
                    assert_ne!(u16::from_be_bytes([stack_map[0], stack_map[1]]), 0);
                    let stack_map_position =
                        stack_map.as_ptr() as usize - factory.classfile_bytes.as_ptr() as usize;
                    (code, code_position, stack_map_position)
                };
                for corruption in [
                    "astore slot",
                    "aload slot",
                    "helper Methodref",
                    "max_stack",
                    "max_locals",
                ] {
                    let expected_reason = match corruption {
                        "astore slot" => "expected astore_2",
                        "aload slot" => "expected aload_2",
                        "helper Methodref" => "does not invoke one exact factory",
                        "max_stack" | "max_locals" => "invalid local factory sequence",
                        _ => unreachable!(),
                    };
                    let mut corrupted = artifacts.clone();
                    let bytes = &mut corrupted.classfiles[factory_index].classfile_bytes;
                    match corruption {
                        "astore slot" => bytes[code_position + 5] = 0x4c,
                        "aload slot" => bytes[code_position + 10] = 0x2b,
                        "helper Methodref" => bytes[code_position + 4] = original_code[13],
                        "max_stack" => {
                            bytes[code_position - 8..code_position - 6].copy_from_slice(&[0, 2]);
                        }
                        "max_locals" => {
                            bytes[code_position - 6..code_position - 4].copy_from_slice(&[0, 2]);
                        }
                        _ => unreachable!(),
                    }
                    let error = validate_jvm_tasty_batch_artifacts(&validated_batch, corrupted)
                        .unwrap_err();
                    assert!(
                        matches!(
                            error,
                            JvmTastyContractError::BatchArtifact {
                                class_index: 2,
                                phase: "cross-class invocation",
                                ref reason,
                                ..
                            } if reason.contains(expected_reason)
                        ),
                        "{corruption} corruption must fail before batch acceptance: {error:?}"
                    );
                }

                let mut corrupted_stack_map = artifacts.clone();
                corrupted_stack_map.classfiles[factory_index].classfile_bytes
                    [stack_map_position + 2] = 0xc8;
                assert_stack_map_corruption_is_rejected_by_jdk(&corrupted_stack_map);
                Ok::<_, JvmTastyContractError>(())
            },
        )
        .unwrap()
        .unwrap();
    }

    fn assert_stack_map_corruption_is_rejected_by_jdk(artifacts: &JvmTastyBatchArtifacts) {
        let required = std::env::var("DOTTY_CLASSFILE_REQUIRE_JDK").as_deref() == Ok("1");
        if Command::new("java").arg("-version").output().is_err()
            || Command::new("javac").arg("-version").output().is_err()
        {
            assert!(!required, "required JDK verifier tools are unavailable");
            eprintln!("skipped StackMapTable corruption control; JDK tools are unavailable");
            return;
        }

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system time follows the Unix epoch")
            .as_nanos();
        let root = TemporaryVerificationDirectory(std::env::temp_dir().join(format!(
            "dotty-reference-local-stackmap-{}-{unique}",
            std::process::id()
        )));
        fs::create_dir_all(&root.0).unwrap();
        for artifact in &artifacts.classfiles {
            let path = root.0.join(&artifact.classfile_path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, &artifact.classfile_bytes).unwrap();
        }
        let driver = root.0.join("VerifyLocalFlow.java");
        fs::write(
            &driver,
            "public final class VerifyLocalFlow { public static void main(String[] args) { if (new example.CounterOwnerFactory().create(1).read() != 1) throw new AssertionError(); } }\n",
        )
        .unwrap();
        let javac = Command::new("javac")
            .args(["--release", "21", "-classpath"])
            .arg(&root.0)
            .arg("-d")
            .arg(&root.0)
            .arg(&driver)
            .output()
            .expect("start javac for isolated StackMapTable control");
        assert!(
            javac.status.success(),
            "javac rejected the isolated verifier driver:\n{}",
            String::from_utf8_lossy(&javac.stderr)
        );
        let java = Command::new("java")
            .args(["-Xverify:all", "-XX:-UsePerfData", "-classpath"])
            .arg(&root.0)
            .arg("VerifyLocalFlow")
            .output()
            .expect("start Java for isolated StackMapTable corruption control");
        let diagnostic = String::from_utf8_lossy(&java.stderr);
        assert!(
            !java.status.success()
                && diagnostic
                    .contains("ClassFormatError: StackMapTable format error: reserved frame type"),
            "the JDK verifier must reject the malformed frame table; stdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&java.stdout),
            diagnostic
        );
    }

    struct TemporaryVerificationDirectory(PathBuf);

    impl Drop for TemporaryVerificationDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
