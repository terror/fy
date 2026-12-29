use super::*;

pub(crate) struct HiddenModule;

impl Lint for HiddenModule {
  fn name(&self) -> &'static str {
    "hidden-module"
  }

  fn run(&self, context: &LintContext) -> Vec<Finding> {
    let symbols = &context.index.symbols;

    let modules = symbols
      .iter()
      .filter(|symbol| matches!(symbol.kind, SymbolKind::Module { .. }))
      .map(|symbol| symbol.name.as_str())
      .collect::<BTreeSet<&str>>();

    let objects = context
      .expressions()
      .iter()
      .filter_map(|expression| match &expression.kind {
        ExpressionKind::Access { object, .. }
        | ExpressionKind::Invoke { object, .. } => {
          Some((object.span.start, object.span.end))
        }
        _ => None,
      })
      .collect::<BTreeSet<(usize, usize)>>();

    context
      .index
      .occurrences
      .iter()
      .filter(|occurrence| {
        objects.contains(&(occurrence.span.start, occurrence.span.end))
      })
      .filter_map(|occurrence| match occurrence.referent {
        Referent::Symbol(symbol) => Some((occurrence.span, &symbols[symbol])),
        Referent::Builtin(_) | Referent::Member { .. } => None,
      })
      .filter(|(_, symbol)| {
        symbol.scope.is_some() && modules.contains(symbol.name.as_str())
      })
      .map(|(span, symbol)| {
        Finding::new(
          span,
          format!("`{}` is a variable here, not the module", symbol.name),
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
      test::case("hidden-module", source, expected);
    }

    let expected = [("foo", "`foo` is a variable here, not the module")];

    case("(import foo) (define (bar foo) foo.bar)", &expected);
    case("(import foo) (define (bar foo) (foo.bar 1))", &expected);
    case("(import foo) (define (bar foo) [foo])", &[]);
    case("(import foo) (define (bar baz) [baz.bar foo.bar])", &[]);
    case("(define (bar foo) foo.bar)", &[]);
  }
}
