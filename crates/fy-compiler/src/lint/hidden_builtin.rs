use super::*;

pub(crate) struct HiddenBuiltin;

impl Lint for HiddenBuiltin {
  fn name(&self) -> &'static str {
    "hidden-builtin"
  }

  fn run(&self, context: &LintContext) -> Vec<(Span, String)> {
    context
      .index
      .symbols
      .iter()
      .filter(|symbol| {
        symbol.scope.is_none()
          && matches!(
            symbol.kind,
            SymbolKind::Function | SymbolKind::Macro | SymbolKind::Variable
          )
          && !symbol.exported
          && context.is_builtin(&symbol.name)
      })
      .map(|symbol| {
        (
          symbol.definition,
          format!("`{}` hides the built-in function", symbol.name),
        )
      })
      .collect()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn warnings() {
    #[track_caller]
    fn case(source: &str, expected: &[(&str, &str)]) {
      TestEnvironment::case("hidden-builtin", source, expected);
    }

    case("(define + 1)", &[("+", "`+` hides the built-in function")]);
    case(
      "(define (raise) 1)",
      &[("raise", "`raise` hides the built-in function")],
    );
    case(
      "(macro (raise) 1)",
      &[("raise", "`raise` hides the built-in function")],
    );
    case(
      "(import host/raise)",
      &[("host/raise", "`raise` hides the built-in function")],
    );
    case("(define (foo) 1)", &[]);
    case("(define + 1) (export +)", &[]);
    case("(fn () (let (raise 1) raise))", &[]);
  }
}
