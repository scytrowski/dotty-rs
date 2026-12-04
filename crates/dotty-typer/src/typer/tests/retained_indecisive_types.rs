use super::*;
use dotty_core::SourceTypeKind;

fn failed_method(text: &str) -> (TyperError, bool) {
    let (parsed, mut store, packages, defs, index, source) = parse_and_name(text);
    let (method, _) = method_definition_and_rhs(&parsed, &store, &index, source, "bad");
    let Some(SourceDefinition::Canonical { tree, .. }) = index.definition_of(method) else {
        panic!()
    };
    let error = {
        let mut typer = SourceTyper::new(&parsed.ast, source, &index, &mut store, defs, &packages);
        typer.complete_symbol(method).unwrap();
        let before = typer.store().checkpoint();
        let error = typer.type_method_definition(tree).unwrap_err();
        assert_eq!(typer.store().checkpoint(), before);
        assert!(typer.typed_ast().iter().next().is_none());
        assert!(typer.source_typed_index().get(source, tree).is_none());
        let retry = typer.type_method_definition(tree).unwrap_err();
        assert_eq!(format!("{error:?}"), format!("{retry:?}"));
        assert_eq!(typer.store().checkpoint(), before);
        error
    };
    let actual = error.compared_types().unwrap().actual.as_ref().unwrap().ty;
    let mut reused = false;
    if !store.types.contains(actual) {
        for _ in 0..32 {
            if store
                .types
                .alloc(Type::Constant(dotty_core::Constant::Char(0x61)))
                == actual
            {
                reused = true;
                break;
            }
        }
        assert!(reused);
    }
    (error, reused)
}

#[test]
fn direct_indecisive_comparisons_keep_types_and_the_original_cause_after_rollback() {
    for (text, is_argument) in [
        (
            "def only(value: Int): Int = value; def bad[T](value: T): Int = only((value: T))",
            true,
        ),
        ("def bad[T](value: T): Int = (value: T)", false),
    ] {
        let (error, reused) = failed_method(text);
        assert!(reused, "an ascription creates a transient compared type");
        assert!(error.mismatched_types().is_none());
        let cause = match &error {
            TyperError::ApplicationArgumentConformanceUnsupported {
                error,
                argument_index: 0,
                ..
            } if is_argument => error,
            TyperError::ExpectedExpressionConformanceUnsupported { error, .. } if !is_argument => {
                error
            }
            _ => panic!("{error:?}"),
        };
        let TypeRelationError::NonClassLikeSymbol {
            symbol,
            kind: SymbolKind::TypeParameter,
        } = &**cause
        else {
            panic!("{cause:?}")
        };
        let types = error.compared_types().unwrap();
        assert!(matches!(&types.actual.as_ref().unwrap().kind,
            SourceTypeKind::TypeParameter { symbol: actual, name } if actual == symbol && &**name == "T"));
        assert_eq!(
            types
                .expected
                .as_ref()
                .unwrap()
                .as_named()
                .unwrap()
                .name
                .as_ref(),
            "Int"
        );
    }
}

#[test]
fn an_indecisive_named_argument_keeps_its_written_index_instead_of_the_formal_index() {
    let (error, _) = failed_method(
        "def only(left: Int, right: Boolean): Int = left; def bad[T](value: T): Int = only(right = true, left = value)",
    );
    assert!(
        matches!(
            error,
            TyperError::ApplicationArgumentConformanceUnsupported {
                argument_index: 1,
                ..
            }
        ),
        "{error:?}"
    );
}
