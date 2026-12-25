use super::*;

pub(crate) struct UnreachableCode;

impl UnreachableCode {
  fn arms(
    span: Span,
    arms: &[(Pattern, Expression)],
    warnings: &mut Vec<(Span, String)>,
  ) {
    let Some(index) = arms
      .iter()
      .position(|(pattern, _)| Self::matches_everything(pattern))
    else {
      return;
    };

    let Some((_, result)) = arms.get(index + 1) else {
      return;
    };

    if result.span != span {
      warnings.push((result.span, "this never runs".into()));
    }
  }

  fn matches_everything(pattern: &Pattern) -> bool {
    let mut stack = vec![pattern];

    while let Some(pattern) = stack.pop() {
      match pattern {
        Pattern::Any | Pattern::Variable(_) => return true,
        Pattern::Constant(_)
        | Pattern::Guard { .. }
        | Pattern::Instance { .. }
        | Pattern::List { .. }
        | Pattern::Map { .. } => {}
        Pattern::Or(patterns) => stack.extend(patterns),
      }
    }

    false
  }
}

impl Lint for UnreachableCode {
  fn name(&self) -> &'static str {
    "unreachable-code"
  }

  fn run(&self, context: &LintContext) -> Vec<(Span, String)> {
    let mut warnings = Vec::new();

    for expression in context.expressions() {
      match &expression.kind {
        ExpressionKind::Block { expressions, .. } => {
          for (raise, next) in
            expressions.iter().zip(expressions.iter().skip(1))
          {
            if context.is_raise(raise) {
              if next.span != expression.span && next.span != raise.span {
                warnings.push((next.span, "this never runs".into()));
              }

              break;
            }
          }
        }
        ExpressionKind::Match { arms, .. } => {
          Self::arms(expression.span, arms, &mut warnings);
        }
        ExpressionKind::Try { catch, .. } => {
          Self::arms(expression.span, catch, &mut warnings);
        }
        _ => {}
      }
    }

    warnings
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn warnings() {
    #[track_caller]
    fn case(source: &str, expected: &[(&str, &str)]) {
      TestEnvironment::case("unreachable-code", source, expected);
    }

    let unreachable = [("2", "this never runs")];

    case("(match 1 0 => 0 1 => 1)", &[]);
    case("(match 1 _ => 1 2 => 2)", &unreachable);
    case("(match 1 foo => foo 2 => 2)", &unreachable);
    case("(match 1 (or 0 _) => 1 2 => 2)", &unreachable);
    case("(match 1 (or (or 0 _) 1) => 1 2 => 2)", &unreachable);
    case("(match 1 (when _ false) => 1 2 => 2)", &[]);
    case("(match 1 _ => 1 2 => 2 3 => 3)", &unreachable);
    case("(try 1 (catch _ => 1 2 => 2))", &unreachable);
    case("(begin (raise 1) 2 3)", &unreachable);
    case("(begin 0 (raise 1) 2)", &unreachable);
    case("(begin (raise 1))", &[]);
    case("(let (raise (fn () 1)) (begin (raise) 2))", &[]);
    case("(macro (die) (match 1 _ => 1 2 => 2)) (die)", &[]);
    case("(macro (t) (try 1 (catch _ => 1 2 => 2))) (t)", &[]);
    case("(macro (m f) (begin (f 1) 2)) (m raise)", &[]);
    case("(macro (m f) (begin (f 1) 2)) (m print)", &[]);
  }
}
