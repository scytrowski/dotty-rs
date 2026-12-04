use crate::core::{AstArena, SourceId, SourceSpan, TreeId, TreeKind, Untyped};
use crate::typer::TyperError;

enum ErrorSite {
    Tree,
    Argument(usize),
    RecordedArgument {
        index: usize,
        value: Option<TreeId<Untyped>>,
    },
    TypeApplication {
        argument: Option<usize>,
    },
    ConstructorTypeArgument(usize),
    IfCondition,
    WhileCondition,
    ReturnValue,
    AssignmentTarget {
        reported_lhs: Option<u32>,
    },
    LocalInitializer,
    RecordedName(SourceSpan),
}

/// Locates a supported typer error in the untyped AST from the original parse.
///
/// - Call arity errors identify the whole call. Argument type mismatches on
///   explicit applications identify the offending argument value. Named argument
///   binding errors identify the written argument.
/// - A type argument count mismatch identifies the explicit type application. A
///   bound violation or unsupported bound comparison on explicit types identifies
///   the type argument. For inferred types a bound violation identifies the call,
///   and a conflicting named contextual
///   argument identifies its value. Failed or ambiguous overload
///   selection, including a candidate with unsupported inference, identifies
///   the whole call. A deferred explicit overloaded type
///   application identifies its written function and type arguments.
/// - Constructor bound violations and unsupported bound comparisons identify
///   the written type argument, or the whole call when the constructor arguments
///   were inferred.
/// - Expected expression type mismatches and unsupported conformance checks
///   identify the checked expression.
///   Local value mismatches or indecisive checks identify the initializer.
///   An indecisive argument check requires its recorded value tree to match the
///   written operand at the reported index, excluding any named label. A failed
///   extension-receiver comparison has no written operand and remains unlocated.
/// - [`TyperError::UnsupportedExpression`] identifies the whole expression
///   reported by the typer in the original untyped AST.
/// - Repeated-application and unsupported polymorphic-shape deferrals identify
///   the reported whole call. A repeated-parameter read identifies that read.
/// - An immutable or non-assignable assignment target identifies the left-hand side.
/// - A condition mismatch or indecisive check points to the `if`/`while` condition.
///   A return mismatch or indecisive check points to its value or the bare `return`.
/// - Missing, ambiguous and wrong-kind names use the position carried by the
///   error when present, otherwise the reported tree's position. A missing
///   member points to its reported expression (the whole selection for `x.y`).
///
/// A missing source position, a position from a different source, an inconsistent recorded name
/// position, or an unsupported tree shape or error variant yields `None`.
pub fn typer_error_span(error: &TyperError, ast: &AstArena<Untyped>) -> Option<SourceSpan> {
    typer_error_span_with(error, |_| Some(ast))
}

/// Resolves the same source position as [`typer_error_span`] across a batch
/// of source files. For a supported error, `ast_for` is called once with its
/// source ID. Return the untyped AST from the original parse, or `None` if
/// that source is unavailable. Unsupported errors do not trigger a lookup.
pub fn typer_error_span_with<'a>(
    error: &TyperError,
    ast_for: impl FnOnce(SourceId) -> Option<&'a AstArena<Untyped>>,
) -> Option<SourceSpan> {
    let (source, tree_index, site) = match *error {
        TyperError::ApplicationArityMismatch {
            source, tree_index, ..
        }
        | TyperError::MissingRequiredArgument {
            source, tree_index, ..
        }
        | TyperError::OverloadApplicationNoApplicable {
            source, tree_index, ..
        }
        | TyperError::AmbiguousOverloadApplication {
            source, tree_index, ..
        }
        | TyperError::OverloadResolutionRequiresUnsupportedCandidate {
            source, tree_index, ..
        }
        | TyperError::ExpectedExpressionTypeMismatch {
            source, tree_index, ..
        }
        | TyperError::ExpectedExpressionConformanceUnsupported {
            source, tree_index, ..
        }
        | TyperError::UnsupportedExpression {
            source, tree_index, ..
        }
        | TyperError::ConflictingInferenceConstraints {
            source, tree_index, ..
        }
        | TyperError::InferredTypeArgumentBoundViolation {
            source, tree_index, ..
        }
        | TyperError::UnknownNamedArgument {
            source, tree_index, ..
        }
        | TyperError::DuplicateNamedArgument {
            source, tree_index, ..
        }
        | TyperError::PositionalAfterNamedArgument {
            source, tree_index, ..
        }
        | TyperError::ExtensionOverload {
            source, tree_index, ..
        }
        | TyperError::ExtensionProviderDependency {
            source, tree_index, ..
        }
        | TyperError::MemberConversionDependency {
            source, tree_index, ..
        }
        | TyperError::VarargsApplicationParameterDeferred {
            source, tree_index, ..
        }
        | TyperError::VarargsParameterReferenceDeferred {
            source, tree_index, ..
        }
        | TyperError::UnsupportedPolymorphicApplicationShape {
            source, tree_index, ..
        }
        | TyperError::MemberNotFound {
            source, tree_index, ..
        } => (source, tree_index, ErrorSite::Tree),
        TyperError::OverloadedTypeApplicationDeferred {
            source, tree_index, ..
        }
        | TyperError::ExplicitTypeApplicationArityMismatch {
            source, tree_index, ..
        } => (
            source,
            tree_index,
            ErrorSite::TypeApplication { argument: None },
        ),
        TyperError::ExplicitTypeArgumentBoundViolation {
            source,
            tree_index,
            parameter_index,
            ..
        }
        | TyperError::ExplicitTypeArgumentBoundCheckUnsupported {
            source,
            tree_index,
            parameter_index,
            ..
        } => (
            source,
            tree_index,
            ErrorSite::TypeApplication {
                argument: Some(parameter_index),
            },
        ),
        TyperError::ConstructorTypeArgumentBoundViolation {
            source,
            tree_index,
            parameter_index,
            ..
        }
        | TyperError::ConstructorTypeArgumentBoundCheckUnsupported {
            source,
            tree_index,
            parameter_index,
            ..
        } => (
            source,
            tree_index,
            ErrorSite::ConstructorTypeArgument(parameter_index),
        ),
        TyperError::ConstructorTypeArgumentArityMismatch {
            source, tree_index, ..
        } => (source, tree_index, ErrorSite::Tree),
        TyperError::TermNameNotFound {
            source,
            tree_index,
            position,
            ..
        }
        | TyperError::AmbiguousTermReference {
            source,
            tree_index,
            position,
            ..
        }
        | TyperError::TypeNameNotFound {
            source,
            tree_index,
            position,
            ..
        }
        | TyperError::WrongTypeNameKind {
            source,
            tree_index,
            position,
            ..
        }
        | TyperError::AmbiguousTypeName {
            source,
            tree_index,
            position,
            ..
        } => (
            source,
            tree_index,
            position.map_or(ErrorSite::Tree, ErrorSite::RecordedName),
        ),
        TyperError::AssignmentTargetImmutable {
            source, tree_index, ..
        } => (
            source,
            tree_index,
            ErrorSite::AssignmentTarget { reported_lhs: None },
        ),
        TyperError::AssignmentLhsNotAssignable {
            source,
            tree_index,
            lhs_tree_index,
            ..
        } => (
            source,
            tree_index,
            ErrorSite::AssignmentTarget {
                reported_lhs: Some(lhs_tree_index),
            },
        ),
        TyperError::IfConditionTypeMismatch {
            source, tree_index, ..
        }
        | TyperError::IfConditionConformanceUnsupported {
            source, tree_index, ..
        } => (source, tree_index, ErrorSite::IfCondition),
        TyperError::WhileConditionTypeMismatch {
            source, tree_index, ..
        }
        | TyperError::WhileConditionConformanceUnsupported {
            source, tree_index, ..
        } => (source, tree_index, ErrorSite::WhileCondition),
        TyperError::ReturnExpressionTypeMismatch {
            source, tree_index, ..
        }
        | TyperError::ReturnExpressionConformanceUnsupported {
            source, tree_index, ..
        } => (source, tree_index, ErrorSite::ReturnValue),
        TyperError::LocalValueTypeMismatch {
            source, tree_index, ..
        }
        | TyperError::LocalValueConformanceUnsupported {
            source, tree_index, ..
        } => (source, tree_index, ErrorSite::LocalInitializer),
        TyperError::ApplicationArgumentTypeMismatch {
            source,
            tree_index,
            argument_index,
            ..
        } => (source, tree_index, ErrorSite::Argument(argument_index)),
        TyperError::ApplicationArgumentConformanceUnsupported {
            source,
            tree_index,
            argument_index,
            argument_tree,
            ..
        } => (
            source,
            tree_index,
            ErrorSite::RecordedArgument {
                index: argument_index,
                value: argument_tree,
            },
        ),
        _ => return None,
    };
    let ast = ast_for(source)?;
    let (_, tree) = ast.iter().nth(tree_index as usize)?;
    let position = tree.position.filter(|span| span.source() == source)?;
    let child = match (site, &tree.kind) {
        (ErrorSite::Tree, _) => return Some(position),
        (ErrorSite::RecordedName(name), _) => {
            let tree_range = position.span().range();
            let name_range = name.span().range();
            return (name.source() == source
                && tree_range.start() <= name_range.start()
                && name_range.end() <= tree_range.end())
            .then_some(name);
        }
        (ErrorSite::TypeApplication { argument }, TreeKind::TypeApply(call)) => match argument {
            Some(index) => *call.args.get(index)?,
            None => return Some(position),
        },
        (ErrorSite::ConstructorTypeArgument(index), TreeKind::Apply(call)) => {
            let TreeKind::Select(select) = &ast.try_get(call.function)?.kind else {
                return None;
            };
            let TreeKind::New(new) = &ast.try_get(select.qualifier)?.kind else {
                return None;
            };
            match &ast.try_get(new.tpt)?.kind {
                TreeKind::AppliedTypeTree(application) => *application.args.get(index)?,
                // No explicit argument token exists for inference failures.
                _ => return Some(position),
            }
        }
        (ErrorSite::Argument(index), TreeKind::Apply(call)) => {
            let arg = *call.args.get(index)?;
            match &ast.try_get(arg)?.kind {
                TreeKind::NamedArg(named) => named.arg,
                _ => arg,
            }
        }
        (ErrorSite::RecordedArgument { index, value }, TreeKind::Apply(call)) => {
            let arg = *call.args.get(index)?;
            let original = match &ast.try_get(arg)?.kind {
                TreeKind::NamedArg(named) => named.arg,
                _ => arg,
            };
            // A receiver comparison has no written operand. A substituted
            // argument value is not the expression observed by the typer.
            if value != Some(original) {
                return None;
            }
            original
        }
        (ErrorSite::AssignmentTarget { reported_lhs }, TreeKind::Assign(assign))
            if reported_lhs.is_none_or(|index| index == assign.lhs.index()) =>
        {
            assign.lhs
        }
        (ErrorSite::IfCondition, TreeKind::If(expr)) => expr.cond,
        (ErrorSite::WhileCondition, TreeKind::While(expr)) => expr.cond,
        (ErrorSite::ReturnValue, TreeKind::Return(expr)) => match expr.expr {
            Some(value) => value,
            None => return Some(position),
        },
        (ErrorSite::LocalInitializer, TreeKind::ValDef(def)) => def.rhs?,
        _ => return None,
    };
    ast.try_get(child)?
        .position
        .filter(|span| span.source() == source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indecisive_arguments_require_the_recorded_value_and_never_choose_a_receiver_operand() {
        use crate::core::{Definitions, SemanticStore};
        let source = SourceId::from_index(7);
        let text = "class C { def bad(): Int = only(right = true, left = value) }";
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut ast = parse_ast(text, source, &mut store);
        let foreign = parse_ast(text, SourceId::from_index(8), &mut store);
        let (call, arguments) = ast
            .iter()
            .find_map(|(tree, node)| match &node.kind {
                TreeKind::Apply(call) => Some((tree, call.args.clone())),
                _ => None,
            })
            .unwrap();
        let values: Vec<_> = arguments
            .iter()
            .map(|tree| match &ast.get(*tree).kind {
                TreeKind::NamedArg(named) => named.arg,
                _ => panic!(),
            })
            .collect();
        let error = |index, value| TyperError::ApplicationArgumentConformanceUnsupported {
            source,
            tree_index: call.index(),
            argument_index: index,
            argument_tree: value,
            actual: defs.int,
            expected: defs.boolean,
            error: Box::new(crate::typer::TypeRelationError::UnsupportedType {
                found: defs.int,
                expected: defs.boolean,
            }),
            types: Box::new(crate::TypeComparisonTypes::capture(
                &store,
                defs.int,
                defs.boolean,
            )),
        };
        let position = ast.get(values[1]).position.unwrap();
        assert_eq!(
            typer_error_span(&error(1, Some(values[1])), &ast),
            Some(position)
        );
        assert_eq!(typer_error_span(&error(1, Some(values[0])), &ast), None);
        assert_eq!(
            typer_error_span(&error(usize::MAX, Some(values[1])), &ast),
            None
        );
        assert_eq!(typer_error_span(&error(1, Some(values[1])), &foreign), None);
        let report = crate::ReportedTyperError::from_typer(error(0, None), |_| Some(&ast));
        assert_eq!(report.source(), Some(source));
        assert_eq!(report.location(), None);
        assert!(report.compared_types().is_some());
        assert!(report.mismatched_types().is_none());
        ast.get_mut(values[1]).position = None;
        assert_eq!(typer_error_span(&error(1, Some(values[1])), &ast), None);
        ast.get_mut(values[1]).position = Some(position);
        let TreeKind::NamedArg(named) = &mut ast.get_mut(arguments[1]).kind else {
            panic!()
        };
        named.arg = values[0];
        assert_eq!(typer_error_span(&error(1, Some(values[1])), &ast), None);
    }
    use crate::core::{
        Apply, ApplyKind, Constant, Definitions, Literal, SemanticStore, SourceId, Span, TextRange,
        Tree, TreeKind,
    };

    fn parse_ast(text: &str, source: SourceId, store: &mut SemanticStore) -> AstArena<Untyped> {
        let parsed = crate::parser::DetachedParse::parse(
            crate::core::SourceText::new(text).unwrap(),
            source,
            crate::lexer::ContextualScanner::new(text).unwrap(),
            Default::default(),
        )
        .into_session(&mut store.names);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        parsed.ast
    }

    #[test]
    fn parameter_mode_deferrals_keep_their_adt_without_a_matching_positioned_tree() {
        let source = SourceId::from_index(7);
        let text = "class C { def f(xs: Int*): Int = { g(1); xs } }";
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut ast = parse_ast(text, source, &mut store);
        let foreign = parse_ast(text, SourceId::from_index(8), &mut store);
        let call = ast
            .iter()
            .find(|(_, n)| matches!(n.kind, TreeKind::Apply(_)))
            .unwrap()
            .0;
        let value = ast.iter().find(|(_, n)| matches!(&n.kind, TreeKind::Ident(i) if store.names.resolve(i.name.text()) == "xs")).unwrap().0;
        for (ordinal, tree, expected) in [(0, call, "g(1)"), (1, call, "g(1)"), (2, value, "xs")] {
            let error = |tree_index| match ordinal {
                0 => TyperError::VarargsApplicationParameterDeferred {
                    source,
                    tree_index,
                    parameter_index: 0,
                },
                1 => TyperError::UnsupportedPolymorphicApplicationShape {
                    source,
                    tree_index,
                    binder: defs.int,
                },
                _ => TyperError::VarargsParameterReferenceDeferred {
                    source,
                    tree_index,
                    symbol: defs.object_class,
                },
            };
            let position = typer_error_span(&error(tree.index()), &ast).unwrap();
            let r = position.span().range();
            assert_eq!(&text[r.start() as usize..r.end() as usize], expected);
            for available in [None, Some(&foreign)] {
                let report =
                    crate::ReportedTyperError::from_typer(error(tree.index()), |_| available);
                assert_eq!(report.source(), Some(source));
                assert_eq!(report.location(), None);
                assert_eq!(report.code(), error(tree.index()).diagnostic_code());
                assert!(matches!(
                    (ordinal, report.error()),
                    (
                        0,
                        TyperError::VarargsApplicationParameterDeferred {
                            parameter_index: 0,
                            ..
                        }
                    ) | (1, TyperError::UnsupportedPolymorphicApplicationShape { .. })
                        | (2, TyperError::VarargsParameterReferenceDeferred { .. })
                ));
            }
            assert_eq!(typer_error_span(&error(u32::MAX), &ast), None);
            ast.get_mut(tree).position = None;
            assert_eq!(typer_error_span(&error(tree.index()), &ast), None);
            ast.get_mut(tree).position = Some(position);
        }
    }

    #[test]
    fn unsupported_explicit_bounds_need_the_original_method_or_constructor_argument() {
        let source = SourceId::from_index(7);
        let text = "class C { def run(): Int = { id[(A & B)](0); new Box[(A & B)](); 1 } }";
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut ast = parse_ast(text, source, &mut store);
        let foreign = parse_ast(text, SourceId::from_index(8), &mut store);
        let method = ast
            .iter()
            .find_map(|(id, n)| match &n.kind {
                TreeKind::TypeApply(app) => Some((id, app.args[0])),
                _ => None,
            })
            .unwrap();
        let constructor = ast
            .iter()
            .find_map(|(id, n)| {
                let TreeKind::Apply(app) = &n.kind else {
                    return None;
                };
                let TreeKind::Select(select) = &ast.get(app.function).kind else {
                    return None;
                };
                let TreeKind::New(new) = &ast.get(select.qualifier).kind else {
                    return None;
                };
                let TreeKind::AppliedTypeTree(ty) = &ast.get(new.tpt).kind else {
                    return None;
                };
                Some((id, ty.args[0]))
            })
            .unwrap();
        for (is_constructor, (tree, argument)) in [(false, method), (true, constructor)] {
            let error = |tree_index, parameter_index| {
                let error = Box::new(crate::typer::TypeRelationError::UnsupportedType {
                    found: defs.int,
                    expected: defs.boolean,
                });
                if is_constructor {
                    TyperError::ConstructorTypeArgumentBoundCheckUnsupported {
                        source,
                        tree_index,
                        parameter_index,
                        constructor: defs.object_class,
                        argument: defs.int,
                        bound: defs.boolean,
                        error,
                    }
                } else {
                    TyperError::ExplicitTypeArgumentBoundCheckUnsupported {
                        source,
                        tree_index,
                        parameter_index,
                        argument: defs.int,
                        bound: defs.boolean,
                        error,
                    }
                }
            };
            let position = ast.get(argument).position.unwrap();
            let r = position.span().range();
            assert_eq!(&text[r.start() as usize..r.end() as usize], "(A & B)");
            assert_eq!(
                typer_error_span(&error(tree.index(), 0), &ast),
                Some(position)
            );
            for (tree_index, ordinal) in [(tree.index(), 1), (argument.index(), 0), (u32::MAX, 0)] {
                assert_eq!(typer_error_span(&error(tree_index, ordinal), &ast), None);
            }
            for available in [None, Some(&foreign)] {
                let report =
                    crate::ReportedTyperError::from_typer(error(tree.index(), 0), |_| available);
                assert_eq!(report.source(), Some(source));
                assert_eq!(report.location(), None);
                assert_eq!(
                    report.render().message,
                    "Cannot check this type argument against its bound"
                );
                assert!(matches!(
                    report.error(),
                    TyperError::ExplicitTypeArgumentBoundCheckUnsupported {
                        parameter_index: 0,
                        ..
                    } | TyperError::ConstructorTypeArgumentBoundCheckUnsupported {
                        parameter_index: 0,
                        ..
                    }
                ));
            }
            ast.get_mut(argument).position = None;
            assert_eq!(typer_error_span(&error(tree.index(), 0), &ast), None);
            ast.get_mut(argument).position = Some(position);
        }
    }

    #[test]
    fn unsupported_expression_conformance_keeps_its_original_adt_and_authenticated_site() {
        let source = SourceId::from_index(7);
        let text = "class Box[A, B](x: A, y: B) { val value: A = y }";
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut ast = parse_ast(text, source, &mut store);
        let foreign = parse_ast(text, SourceId::from_index(8), &mut store);
        let tree = ast
            .iter()
            .find_map(|(tree, node)| match &node.kind {
                TreeKind::ValDef(value) if value.rhs.is_some() => Some((tree, value.rhs.unwrap())),
                _ => None,
            })
            .unwrap()
            .1;
        let error = || TyperError::ExpectedExpressionConformanceUnsupported {
            source,
            tree_index: tree.index(),
            actual: defs.int,
            expected: defs.boolean,
            error: Box::new(crate::typer::TypeRelationError::UnsupportedType {
                found: defs.int,
                expected: defs.boolean,
            }),
            types: Box::new(crate::TypeComparisonTypes::capture(
                &store,
                defs.int,
                defs.boolean,
            )),
        };
        let report = crate::ReportedTyperError::from_typer(error(), |_| Some(&ast));
        let span = report.location().unwrap().span().range();
        assert_eq!(&text[span.start() as usize..span.end() as usize], "y");
        assert_eq!(
            report.code(),
            Some("typer.expected_expression_conformance_unsupported")
        );
        assert!(
            matches!(report.error(), TyperError::ExpectedExpressionConformanceUnsupported { error, .. }
            if matches!(**error, crate::typer::TypeRelationError::UnsupportedType { found, expected } if found == defs.int && expected == defs.boolean))
        );
        assert_eq!(
            report.render().message,
            "Cannot check expression conformance for these types"
        );
        for available in [None, Some(&foreign)] {
            let report = crate::ReportedTyperError::from_typer(error(), |_| available);
            assert_eq!(report.source(), Some(source));
            assert_eq!(report.location(), None);
        }
        ast.get_mut(tree).position = None;
        assert_eq!(typer_error_span(&error(), &ast), None);
        let mut outside = error();
        if let TyperError::ExpectedExpressionConformanceUnsupported { tree_index, .. } =
            &mut outside
        {
            *tree_index = u32::MAX;
        }
        assert_eq!(typer_error_span(&outside, &ast), None);
    }

    #[test]
    fn deferred_overloaded_type_application_keeps_exact_site_and_original_error() {
        let source = SourceId::from_index(7);
        let text = "class C { def run(): Int = o.pick[Int](7) }";
        let mut store = SemanticStore::new();
        let mut ast = parse_ast(text, source, &mut store);
        let foreign = parse_ast(text, SourceId::from_index(8), &mut store);
        let tree = ast
            .iter()
            .find(|(_, n)| matches!(n.kind, TreeKind::TypeApply(_)))
            .unwrap()
            .0;
        let error = || TyperError::OverloadedTypeApplicationDeferred {
            source,
            tree_index: tree.index(),
        };
        let report = crate::ReportedTyperError::from_typer(error(), |_| Some(&ast));
        assert!(
            matches!(report.error(), TyperError::OverloadedTypeApplicationDeferred { source: s, tree_index } if *s == source && *tree_index == tree.index())
        );
        let range = report.location().unwrap().span().range();
        assert_eq!(
            &text[range.start() as usize..range.end() as usize],
            "o.pick[Int]"
        );
        for available in [None, Some(&foreign)] {
            let report = crate::ReportedTyperError::from_typer(error(), |_| available);
            assert_eq!(report.source(), Some(source));
            assert_eq!(report.location(), None);
        }
        ast.get_mut(tree).position = None;
        assert_eq!(typer_error_span(&error(), &ast), None);
    }

    #[test]
    fn unsupported_overload_keeps_its_typed_candidate_and_authenticated_call_span() {
        let source = SourceId::from_index(7);
        let text = "class C { def run(): Int = o.pick(y = 2, x = 1) }";
        let mut store = SemanticStore::new();
        let mut ast = parse_ast(text, source, &mut store);
        let foreign = parse_ast(text, SourceId::from_index(8), &mut store);
        let tree = ast
            .iter()
            .find(|(_, n)| matches!(n.kind, TreeKind::Apply(_)))
            .unwrap()
            .0;
        let candidate = Definitions::bootstrap(&mut store).any_class;
        let error = || TyperError::OverloadResolutionRequiresUnsupportedCandidate {
            source,
            tree_index: tree.index(),
            candidate,
        };
        let report = crate::ReportedTyperError::from_typer(error(), |_| Some(&ast));
        assert!(
            matches!(report.error(), TyperError::OverloadResolutionRequiresUnsupportedCandidate { source: s, tree_index, candidate: c } if *s == source && *tree_index == tree.index() && *c == candidate)
        );
        let range = report.location().unwrap().span().range();
        assert_eq!(
            &text[range.start() as usize..range.end() as usize],
            "o.pick(y = 2, x = 1)"
        );
        for available in [None, Some(&foreign)] {
            let report = crate::ReportedTyperError::from_typer(error(), |_| available);
            assert_eq!(report.source(), Some(source));
            assert_eq!(report.location(), None);
        }
        let outside = TyperError::OverloadResolutionRequiresUnsupportedCandidate {
            source,
            tree_index: u32::MAX,
            candidate,
        };
        assert_eq!(typer_error_span(&outside, &ast), None);
        ast.get_mut(tree).position = None;
        assert_eq!(typer_error_span(&error(), &ast), None);
    }

    #[test]
    fn unsupported_expression_keeps_its_source_when_the_site_is_unavailable() {
        let source = SourceId::from_index(7);
        let other = SourceId::from_index(8);
        let text = "class C { def f(): Int = try 1 finally () }";
        let mut store = SemanticStore::new();
        let mut ast = parse_ast(text, source, &mut store);
        let foreign = parse_ast(text, other, &mut store);
        let tree = ast
            .iter()
            .find(|(_, node)| {
                matches!(
                    node.kind,
                    TreeKind::PhaseSpecific(crate::core::UntypedNode::ParsedTry(_))
                )
            })
            .unwrap()
            .0;
        ast.get_mut(tree).position = None;
        for available in [None, Some(&ast), Some(&foreign)] {
            let error = TyperError::UnsupportedExpression {
                source,
                tree_index: tree.index(),
                expression_kind: "try",
            };
            let report = crate::ReportedTyperError::from_typer(error, |id| {
                assert_eq!(id, source);
                available
            });
            assert_eq!(report.source(), Some(source));
            assert_eq!(report.location(), None);
        }
    }

    #[test]
    fn explicit_bound_violation_requires_an_argument_of_the_reported_type_application() {
        let source = SourceId::from_index(1);
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let ast = parse_ast("class C { def f(): Int = g[Int](0) }", source, &mut store);
        let (id, argument) = ast
            .iter()
            .find_map(|(id, tree)| match &tree.kind {
                TreeKind::TypeApply(call) => Some((id, call.args[0])),
                _ => None,
            })
            .unwrap();
        let error = |tree_index, parameter_index| TyperError::ExplicitTypeArgumentBoundViolation {
            source,
            tree_index,
            parameter_index,
            argument: defs.int,
            bound: defs.boolean,
            side: crate::typer::TypeArgumentBoundSide::Upper,
        };
        assert_eq!(
            typer_error_span(&error(id.index(), 0), &ast),
            ast.get(argument).position
        );
        assert_eq!(typer_error_span(&error(id.index(), 1), &ast), None);
        assert_eq!(typer_error_span(&error(argument.index(), 0), &ast), None);
    }

    #[test]
    fn non_assignable_target_must_match_the_reported_left_hand_side() {
        let source = SourceId::from_index(1);
        let ast = parse_ast(
            "class C { def f(n: Int): Unit = n = 2 }",
            source,
            &mut SemanticStore::new(),
        );
        let (id, assign) = ast
            .iter()
            .find_map(|(id, tree)| match &tree.kind {
                TreeKind::Assign(assign) => Some((id, assign)),
                _ => None,
            })
            .unwrap();
        let error = |lhs_tree_index| TyperError::AssignmentLhsNotAssignable {
            source,
            tree_index: id.index(),
            lhs_tree_index,
            expression_kind: "Ident",
        };
        assert_eq!(
            typer_error_span(&error(assign.lhs.index()), &ast),
            ast.get(assign.lhs).position
        );
        assert_eq!(typer_error_span(&error(assign.rhs.index()), &ast), None);
    }

    #[test]
    fn a_return_with_an_unpositioned_value_is_distinct_from_a_bare_return() {
        let source = SourceId::from_index(1);
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut ast = parse_ast(
            "class C { def f(): Int = return false }",
            source,
            &mut store,
        );
        let (tree, value) = ast
            .iter()
            .find_map(|(id, tree)| match &tree.kind {
                TreeKind::Return(expr) => Some((id, expr.expr?)),
                _ => None,
            })
            .unwrap();
        let error = TyperError::ReturnExpressionTypeMismatch {
            source,
            tree_index: tree.index(),
            actual: defs.boolean,
            expected: defs.int,
            types: Box::new(crate::TypeMismatchTypes::capture(
                &store,
                defs.boolean,
                defs.int,
            )),
        };
        assert_eq!(typer_error_span(&error, &ast), ast.get(value).position);
        ast.get_mut(value).position = None;
        assert_eq!(typer_error_span(&error, &ast), None);
    }

    #[test]
    fn recorded_name_position_must_belong_to_the_reported_source_tree() {
        let source = SourceId::from_index(1);
        let other = SourceId::from_index(2);
        let text = "class A { def f() = missing }";
        let mut store = SemanticStore::new();
        let ast = parse_ast(text, source, &mut store);
        let foreign = parse_ast(text, other, &mut store);
        let (tree, name, position) = ast
            .iter()
            .find_map(|(tree, node)| match &node.kind {
                TreeKind::Ident(id) if store.names.resolve(id.name.text()) == "missing" => {
                    Some((tree, id.name, node.position.unwrap()))
                }
                _ => None,
            })
            .unwrap();
        let error = |position| TyperError::TermNameNotFound {
            source,
            tree_index: tree.index(),
            name,
            position,
        };
        let range = position.span().range();
        let recorded = SourceSpan::new(source, Span::new(range, Some(range.start())).unwrap());
        assert_eq!(
            typer_error_span(&error(Some(recorded)), &ast),
            Some(recorded)
        );
        assert_eq!(typer_error_span(&error(None), &ast), Some(position));
        assert_eq!(typer_error_span(&error(Some(recorded)), &foreign), None);
        assert_eq!(
            typer_error_span(&error(Some(SourceSpan::new(other, recorded.span()))), &ast),
            None
        );
        let outside = SourceSpan::new(source, Span::without_point(TextRange::new(0, 1).unwrap()));
        assert_eq!(typer_error_span(&error(Some(outside)), &ast), None);
    }

    #[test]
    fn local_value_mismatch_requires_an_initializer_from_the_same_source() {
        let source = SourceId::from_index(3);
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let mut ast = parse_ast(
            "class A { def f(): Int = { val n: Int = false; n } }",
            source,
            &mut store,
        );
        let (local, rhs) = ast
            .iter()
            .find_map(|(tree, node)| match &node.kind {
                TreeKind::ValDef(def) => Some((tree, def.rhs?)),
                _ => None,
            })
            .unwrap();
        let error = TyperError::LocalValueTypeMismatch {
            source,
            tree_index: local.index(),
            actual: defs.boolean,
            expected: defs.int,
            types: Box::new(crate::TypeMismatchTypes::capture(
                &store,
                defs.boolean,
                defs.int,
            )),
        };
        let position = ast.get(rhs).position.unwrap();
        assert_eq!(typer_error_span(&error, &ast), Some(position));
        ast.get_mut(rhs).position = Some(SourceSpan::new(SourceId::from_index(4), position.span()));
        assert_eq!(typer_error_span(&error, &ast), None);
        let TreeKind::ValDef(def) = &mut ast.get_mut(local).kind else {
            unreachable!()
        };
        def.rhs = None;
        assert_eq!(typer_error_span(&error, &ast), None);
    }

    #[test]
    fn argument_mismatch_requires_a_positioned_argument_in_the_same_source_as_the_call() {
        let source = SourceId::from_index(7);
        let other = SourceId::from_index(8);
        let position = |source, start, end| {
            SourceSpan::new(
                source,
                Span::without_point(TextRange::new(start, end).unwrap()),
            )
        };
        let argument_span = position(source, 2, 6);
        let mut ast = AstArena::<Untyped>::new();
        let argument = ast.alloc(Tree {
            kind: TreeKind::Literal(Literal {
                value: Constant::Boolean(true),
            }),
            position: Some(argument_span),
            ty: (),
        });
        let call = ast.alloc(Tree {
            kind: TreeKind::Apply(Apply {
                function: argument,
                args: vec![argument],
                kind: ApplyKind::Regular,
            }),
            position: Some(position(source, 0, 7)),
            ty: (),
        });
        let defs = Definitions::bootstrap(&mut SemanticStore::new());
        let mismatch = |tree_index, argument_index| TyperError::ApplicationArgumentTypeMismatch {
            source,
            tree_index,
            argument_index,
            actual: defs.boolean,
            expected: defs.int,
            actual_description: "Boolean".into(),
            types: Box::new(crate::typer::TypeMismatchTypes {
                actual: Err(crate::core::SourceTypeError::Unavailable(defs.boolean)),
                expected: Err(crate::core::SourceTypeError::Unavailable(defs.int)),
            }),
            expected_description: "Int".into(),
        };
        let error = mismatch(call.index(), 0);
        assert_eq!(typer_error_span(&error, &ast), Some(argument_span));
        assert_eq!(typer_error_span(&mismatch(call.index(), 1), &ast), None);
        assert_eq!(typer_error_span(&mismatch(argument.index(), 0), &ast), None);
        let mut store = SemanticStore::new();
        let named = ast.alloc(Tree {
            kind: TreeKind::NamedArg(crate::core::ast::NamedArg {
                name: *crate::core::TermName::new(store.names.intern("flag")).as_name(),
                arg: argument,
            }),
            position: Some(position(source, 1, 6)),
            ty: (),
        });
        let TreeKind::Apply(app) = &mut ast.get_mut(call).kind else {
            unreachable!()
        };
        app.kind = ApplyKind::Using;
        app.args[0] = named;
        assert_eq!(typer_error_span(&error, &ast), Some(argument_span));
        ast.get_mut(call).position = Some(position(other, 0, 7));
        assert_eq!(typer_error_span(&error, &ast), None);
        ast.get_mut(call).position = Some(position(source, 0, 7));
        ast.get_mut(argument).position = Some(position(other, 2, 6));
        assert_eq!(typer_error_span(&error, &ast), None);
        ast.get_mut(argument).position = None;
        assert_eq!(typer_error_span(&error, &ast), None);
    }

    #[test]
    fn arity_error_requires_a_position_at_the_reported_slot_in_its_source() {
        let source = SourceId::from_index(7);
        let position = SourceSpan::new(
            source,
            Span::new(TextRange::new(3, 9).unwrap(), Some(5)).unwrap(),
        );
        let mut ast = AstArena::<Untyped>::new();
        let literal = ast.alloc(Tree {
            kind: TreeKind::Literal(Literal {
                value: Constant::Unit,
            }),
            position: None,
            ty: (),
        });
        let call = ast.alloc(Tree {
            kind: TreeKind::Apply(Apply {
                function: literal,
                args: vec![],
                kind: ApplyKind::Regular,
            }),
            position: Some(position),
            ty: (),
        });
        let error = |source, tree_index| TyperError::ApplicationArityMismatch {
            source,
            tree_index,
            expected: 1,
            actual: 0,
        };
        assert_eq!(
            typer_error_span(&error(source, call.index()), &ast),
            Some(position)
        );
        assert_eq!(
            typer_error_span(&error(SourceId::from_index(8), call.index()), &ast),
            None
        );
        assert_eq!(
            typer_error_span(&error(source, literal.index()), &ast),
            None
        );
        assert_eq!(typer_error_span(&error(source, u32::MAX), &ast), None);
        assert_eq!(
            typer_error_span_with(&error(source, call.index()), |id| {
                assert_eq!(id, source);
                Some(&ast)
            }),
            Some(position)
        );
        assert_eq!(
            typer_error_span_with(&error(source, call.index()), |_| None),
            None
        );
        assert_eq!(
            typer_error_span_with(&error(SourceId::from_index(8), call.index()), |_| Some(
                &ast
            )),
            None
        );
        let type_arguments = TyperError::ExplicitTypeApplicationArityMismatch {
            source,
            tree_index: call.index(),
            expected: 1,
            actual: 0,
        };
        assert_eq!(typer_error_span(&type_arguments, &ast), None);
        let unsupported = TyperError::TreeOutsideArena {
            source,
            tree_index: u32::MAX,
        };
        assert_eq!(
            typer_error_span_with(&unsupported, |_| panic!("unexpected AST lookup")),
            None
        );
    }
}
