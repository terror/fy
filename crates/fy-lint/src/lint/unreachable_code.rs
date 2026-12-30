use super::*;

pub(crate) struct UnreachableCode;

impl UnreachableCode {
  fn arms(span: Span, arms: &[(Pattern, Expression)]) -> Vec<Finding> {
    let last = arms
      .iter()
      .position(|(pattern, _)| Self::covers(pattern, &Pattern::Any))
      .map_or(arms.len(), |index| arms.len().min(index + 2));

    arms[..last]
      .iter()
      .enumerate()
      .filter(|(index, (pattern, result))| {
        result.span != span
          && arms[..*index]
            .iter()
            .any(|(earlier, _)| Self::covers(earlier, pattern))
      })
      .map(|(_, (_, result))| Self::finding(result))
      .collect()
  }

  fn block(
    span: Span,
    expressions: &[Expression],
    context: &LintContext,
  ) -> Option<Finding> {
    let index = expressions
      .iter()
      .position(|expression| context.diverges(expression))?;

    let next = expressions.get(index + 1)?;

    (next.span != span && next.span != expressions[index].span)
      .then(|| Self::finding(next))
  }

  fn covers(pattern: &Pattern, other: &Pattern) -> bool {
    match (pattern, other) {
      (Pattern::Any | Pattern::Variable(_), _) => true,
      (Pattern::Guard { .. }, _) => false,
      (_, Pattern::Guard { pattern: other, .. }) => {
        Self::covers(pattern, other)
      }
      (_, Pattern::Or(others)) => {
        others.iter().all(|other| Self::covers(pattern, other))
      }
      (Pattern::Or(patterns), _) => {
        patterns.iter().any(|pattern| Self::covers(pattern, other))
      }
      (Pattern::Constant(constant), Pattern::Constant(other)) => {
        constant == other
      }
      (
        Pattern::Instance { fields, structure },
        Pattern::Instance {
          fields: others,
          structure: other,
        },
      ) => {
        structure == other
          && fields.iter().all(|(field, pattern)| {
            let other = others
              .iter()
              .find(|(other, _)| other == field)
              .map_or(&Pattern::Any, |(_, other)| other);

            Self::covers(pattern, other)
          })
      }
      (
        Pattern::List { items, rest },
        Pattern::List {
          items: others,
          rest: other,
        },
      ) => {
        let length = match rest {
          Some(rest) => {
            others.len() >= items.len() && Self::covers(rest, &Pattern::Any)
          }
          None => others.len() == items.len() && other.is_none(),
        };

        length
          && items
            .iter()
            .zip(others)
            .all(|(item, other)| Self::covers(item, other))
      }
      (
        Pattern::Map { entries, rest },
        Pattern::Map {
          entries: others,
          rest: other,
        },
      ) => {
        rest.as_ref().is_none_or(|rest| {
          other.is_some() && Self::covers(rest, &Pattern::Any)
        }) && entries.iter().all(|(key, pattern)| {
          others.iter().any(|(other_key, other)| {
            key == other_key && Self::covers(pattern, other)
          })
        })
      }
      (
        Pattern::Constant(_)
        | Pattern::Instance { .. }
        | Pattern::List { .. }
        | Pattern::Map { .. },
        _,
      ) => false,
    }
  }

  fn finding(expression: &Expression) -> Finding {
    Finding::new(expression.span, "this never runs")
  }
}

impl Lint for UnreachableCode {
  fn is_unnecessary(&self) -> bool {
    true
  }

  fn name(&self) -> &'static str {
    "unreachable-code"
  }

  fn run(&self, context: &LintContext) -> Vec<Finding> {
    context
      .expressions()
      .iter()
      .flat_map(|expression| match &expression.kind {
        ExpressionKind::Block { expressions, .. } => {
          Self::block(expression.span, expressions, context)
            .into_iter()
            .collect()
        }
        ExpressionKind::Match { arms, .. }
        | ExpressionKind::Try { catch: arms, .. } => {
          Self::arms(expression.span, arms)
        }
        _ => Vec::new(),
      })
      .collect()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  const UNREACHABLE: [(&str, &str); 1] = [("2", "this never runs")];

  #[track_caller]
  fn check(source: &str, expected: &[(&str, &str)]) {
    test::case("unreachable-code", source, expected);
  }

  #[test]
  fn covered_arms() {
    #[track_caller]
    fn case(pattern: &str, other: &str, expected: &[(&str, &str)]) {
      check(
        &format!(
          "(struct Foo foo bar) (struct Bar foo) (fn (foo) (match foo {pattern} => 1 {other} => 2))"
        ),
        expected,
      );
    }

    case("1", "1", &UNREACHABLE);
    case("(or 0 1)", "1", &UNREACHABLE);
    case("(or 0 1)", "(or 1 0)", &UNREACHABLE);
    case("1", "(when 1 true)", &UNREACHABLE);
    case("[_]", "[1]", &UNREACHABLE);
    case("[_ & _]", "[1 1]", &UNREACHABLE);
    case("{foo: _}", "{foo: 1 bar: 1}", &UNREACHABLE);
    case("{foo: _ & _}", "{foo: 1 & _}", &UNREACHABLE);
    case("(Foo foo: _)", "(Foo bar: 1)", &UNREACHABLE);
    case("(Foo foo: 1)", "(Foo 1 1)", &UNREACHABLE);

    case("0", "1", &[]);
    case("1", "1.0", &[]);
    case("(or 0 1)", "(or 1 3)", &[]);
    case("(when 1 true)", "1", &[]);
    case("[_]", "[1 1]", &[]);
    case("[_]", "[_ & _]", &[]);
    case("[1 & _]", "[]", &[]);
    case("[0]", "[1]", &[]);
    case("[_ & [_]]", "[1]", &[]);
    case("{foo: _}", "{bar: _}", &[]);
    case("{foo: 0}", "{foo: 1}", &[]);
    case("{foo: _ & _}", "{foo: _}", &[]);
    case("(Foo foo: 1)", "(Foo bar: 1)", &[]);
    case("(Foo foo: _)", "(Bar foo: _)", &[]);
  }

  #[test]
  fn divergence() {
    #[track_caller]
    fn case(expression: &str, expected: &[(&str, &str)]) {
      check(&format!("(fn () {expression} 2)"), expected);
    }

    case("((raise 1))", &UNREACHABLE);
    case("(print (raise 1))", &UNREACHABLE);
    case("[(raise 1)]", &UNREACHABLE);
    case("{foo: (raise 1)}", &UNREACHABLE);
    case("(+ 1 (raise 1))", &UNREACHABLE);
    case("(define foo (raise 1))", &UNREACHABLE);
    case("(let (foo (raise 1)) 1)", &UNREACHABLE);
    case("(let foo (bar 1) (raise 1))", &UNREACHABLE);
    case("(if (raise 1) 1 1)", &UNREACHABLE);
    case("(if 1 (raise 1) (raise 1))", &UNREACHABLE);
    case("(match (raise 1) _ => 1)", &UNREACHABLE);
    case("(match 1 0 => (raise 1) _ => (raise 1))", &UNREACHABLE);
    case("(try 1 (finally (raise 1)))", &UNREACHABLE);
    case("(try (raise 1) (finally 1))", &UNREACHABLE);
    case("(try (raise 1) (catch _ => (raise 1)))", &UNREACHABLE);
    case("(while (raise 1) 1)", &UNREACHABLE);
    case("(for (foo (raise 1)) 1)", &UNREACHABLE);
    case("(and (raise 1) 1)", &UNREACHABLE);

    case("(if 1 (raise 1) 1)", &[]);
    case("(match 1 0 => (raise 1) _ => 1)", &[]);
    case("(try (raise 1) (catch _ => 1))", &[]);
    case("(while 1 (raise 1))", &[]);
    case("(for (foo []) (raise 1))", &[]);
    case("(and 1 (raise 1))", &[]);
    case("(fn () (raise 1))", &[]);
    case("(fn (foo: (raise 1)) foo)", &[]);
  }

  #[test]
  fn warnings() {
    check("(match 1 0 => 0 1 => 1)", &[]);
    check("(match 1 _ => 1 2 => 2)", &UNREACHABLE);
    check("(match 1 foo => foo 2 => 2)", &UNREACHABLE);
    check("(match 1 (or 0 _) => 1 2 => 2)", &UNREACHABLE);
    check("(match 1 (or (or 0 _) 1) => 1 2 => 2)", &UNREACHABLE);
    check("(match 1 (when _ false) => 1 2 => 2)", &[]);
    check("(match 1 _ => 1 2 => 2 3 => 3)", &UNREACHABLE);
    check("(try 1 (catch _ => 1 2 => 2))", &UNREACHABLE);
    check("(begin (raise 1) 2 3)", &UNREACHABLE);
    check("(begin 0 (raise 1) 2)", &UNREACHABLE);
    check("(begin (raise 1))", &[]);
    check("(let (raise (fn () 1)) (begin (raise) 2))", &[]);
    check("(macro (die) (match 1 _ => 1 2 => 2)) (die)", &[]);
    check("(macro (t) (try 1 (catch _ => 1 2 => 2))) (t)", &[]);
    check("(macro (m f) (begin (f 1) 2)) (m raise)", &[]);
    check("(macro (m f) (begin (f 1) 2)) (m print)", &[]);
    check(
      "(macro (m foo bar) (begin (foo 1) bar)) (m raise 2)",
      &UNREACHABLE,
    );
    check(
      "(macro (m) 1) (begin (raise 1) (m))",
      &[("(m)", "this never runs")],
    );
  }
}
