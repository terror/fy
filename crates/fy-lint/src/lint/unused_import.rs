use super::*;

pub(crate) struct UnusedImport;

impl Lint for UnusedImport {
  fn is_unnecessary(&self) -> bool {
    true
  }

  fn name(&self) -> &'static str {
    "unused-import"
  }

  fn run(&self, context: &LintContext) -> Vec<Finding> {
    context.unused(|symbol| {
      !symbol.exported
        && matches!(
          symbol.kind,
          SymbolKind::Imported { .. } | SymbolKind::Module { .. }
        )
    })
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn warnings() {
    #[track_caller]
    fn case(source: &str, expected: &[(&str, &str)]) {
      test::case("unused-import", source, expected);
    }

    case("(import foo)", &[("foo", "`foo` is never used")]);
    case("(import foo) foo.bar", &[]);
    case(
      "(import foo only: [bar])",
      &[("bar", "`bar` is never used")],
    );
    case("(import foo only: [bar]) bar", &[]);
    case("(import foo) (export foo)", &[]);
    case("(import _foo)", &[]);
    case(
      "(import missing)",
      &[("missing", "`missing` is never used")],
    );
  }
}
