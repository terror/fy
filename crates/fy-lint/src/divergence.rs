use super::*;

pub(crate) struct Divergence {
  expressions: BTreeSet<*const Expression>,
  raises: BTreeSet<(usize, usize)>,
}

impl Divergence {
  pub(crate) fn contains(&self, expression: &Expression) -> bool {
    self.expressions.contains(&ptr::from_ref(expression))
  }

  fn diverges(&self, expression: &Expression) -> bool {
    let diverges = |expression: &Expression| self.contains(expression);

    let any = |expressions: &[Expression]| expressions.iter().any(diverges);

    match &expression.kind {
      ExpressionKind::Access { object, .. } => diverges(object),
      ExpressionKind::And(expressions) | ExpressionKind::Or(expressions) => {
        expressions.first().is_some_and(diverges)
      }
      ExpressionKind::Assign { value, .. }
      | ExpressionKind::AssignGlobal { value, .. }
      | ExpressionKind::Bind { value, .. }
      | ExpressionKind::Define { value, .. }
      | ExpressionKind::Test { value, .. } => diverges(value),
      ExpressionKind::AssignField { object, value, .. } => {
        diverges(object) || diverges(value)
      }
      ExpressionKind::Binary { left, right, .. } => {
        diverges(left) || diverges(right)
      }
      ExpressionKind::Block { expressions, .. }
      | ExpressionKind::Interpolate(expressions) => any(expressions),
      ExpressionKind::Call {
        arguments,
        function,
      } => {
        self
          .raises
          .contains(&(function.span.start, function.span.end))
          || diverges(function)
          || arguments.iter().any(|(_, expression)| diverges(expression))
      }
      ExpressionKind::Constant(_)
      | ExpressionKind::Global(_)
      | ExpressionKind::Lambda(_)
      | ExpressionKind::Structure { .. }
      | ExpressionKind::Variable(_) => false,
      ExpressionKind::Fold { arguments, .. }
      | ExpressionKind::Intrinsic { arguments, .. } => any(arguments),
      ExpressionKind::For { list, .. } => diverges(list),
      ExpressionKind::If {
        otherwise,
        test,
        then,
      } => diverges(test) || diverges(then) && diverges(otherwise),
      ExpressionKind::Instance { fields, .. } => any(fields),
      ExpressionKind::Invoke {
        arguments, object, ..
      } => {
        diverges(object)
          || arguments.iter().any(|(_, expression)| diverges(expression))
      }
      ExpressionKind::Let { bindings, body } => {
        bindings.iter().any(|(_, value)| diverges(value)) || diverges(body)
      }
      ExpressionKind::List(items) => {
        items.iter().any(|(_, value)| diverges(value))
      }
      ExpressionKind::Loop(named) => {
        any(&named.arguments) || diverges(&named.lambda.body)
      }
      ExpressionKind::Map(entries) => {
        entries.iter().any(|(_, value)| diverges(value))
      }
      ExpressionKind::Match { arms, value } => {
        diverges(value)
          || !arms.is_empty() && arms.iter().all(|(_, result)| diverges(result))
      }
      ExpressionKind::Try {
        body,
        catch,
        finally,
      } => {
        finally
          .as_ref()
          .is_some_and(|expression| diverges(expression))
          || diverges(body)
            && (catch.is_empty()
              || catch.iter().all(|(_, result)| diverges(result)))
      }
      ExpressionKind::While { test, .. } => diverges(test),
      ExpressionKind::With { entries, object } => {
        diverges(object) || entries.iter().any(|(_, value)| diverges(value))
      }
    }
  }

  pub(crate) fn new(expressions: &[&Expression], index: &Index) -> Self {
    let raises = index
      .occurrences
      .iter()
      .filter(|occurrence| {
        matches!(
          &occurrence.referent,
          Referent::Builtin(name) if name == "raise"
        )
      })
      .map(|occurrence| (occurrence.span.start, occurrence.span.end))
      .collect();

    let mut divergence = Self {
      expressions: BTreeSet::new(),
      raises,
    };

    for expression in expressions.iter().rev() {
      if divergence.diverges(expression) {
        divergence.expressions.insert(ptr::from_ref(*expression));
      }
    }

    divergence
  }
}
