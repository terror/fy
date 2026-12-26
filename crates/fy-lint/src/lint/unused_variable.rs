use super::*;

pub(crate) struct UnusedVariable;

impl Lint for UnusedVariable {
  fn is_unnecessary(&self) -> bool {
    true
  }

  fn name(&self) -> &'static str {
    "unused-variable"
  }

  fn run(&self, context: &LintContext) -> Vec<Finding> {
    context.unused(|symbol| {
      symbol.scope.is_some()
        && matches!(symbol.kind, SymbolKind::Function | SymbolKind::Variable)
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
      test::case("unused-variable", source, expected);
    }

    case("(fn () (let (foo 1) 2))", &[("foo", "`foo` is never used")]);
    case("(fn () (let (foo 1) foo))", &[]);
    case("(define foo 1)", &[]);
    case("(fn (foo: 1) 1)", &[]);
    case("(fn () (let (_foo 1) 2))", &[]);
    case("(fn () (let (foo 1) {foo:}))", &[]);
    case("(fn () (let (foo 1) (fn () foo)))", &[]);
    case(
      "(fn () (let (foo 1) (match 1 (when _ foo) => 2 _ => 3)))",
      &[],
    );
    case("(fn () (let (foo 1) (fn (bar: foo) bar)))", &[]);
    case("(fn () (let (foo 1) (let loop (x foo) (loop x))))", &[]);
    case(
      "(fn () (define (bar) 1) 2)",
      &[("bar", "`bar` is never used")],
    );
    case(
      "(macro (twice body) (begin body body)) (fn () (twice (let (foo 1) foo)))",
      &[],
    );
    case(
      "(macro (twice body) (begin body body)) (fn () (twice (let (foo 1) 2)))",
      &[("foo", "`foo` is never used")],
    );
    case(
      "(macro (twice x) (begin x x)) (fn () (let (foo 1) (twice foo)))",
      &[],
    );
    case("(macro (m) (let (foo 1) 2)) (fn () (m))", &[]);
  }
}
