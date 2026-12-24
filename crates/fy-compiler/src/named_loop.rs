use super::*;

#[derive(Debug)]
pub(crate) struct NamedLoop {
  pub(crate) arguments: Vec<Expression>,
  inline: OnceCell<bool>,
  pub(crate) lambda: Lambda,
  pub(crate) variable: Rc<Variable>,
}

impl NamedLoop {
  pub(crate) fn is_inline(&self) -> bool {
    *self.inline.get_or_init(|| {
      self.lambda.labels.is_empty()
        && self.lambda.rest.is_none()
        && self.arguments.len() == self.lambda.positional.len()
        && self.jumps(&self.lambda.body) == self.variable.uses.get()
    })
  }

  fn jumps(&self, expression: &Expression) -> usize {
    let last = |expressions: &[Expression]| {
      expressions
        .last()
        .map_or(0, |expression| self.jumps(expression))
    };

    match &expression.kind {
      ExpressionKind::And(expressions)
      | ExpressionKind::Block { expressions, .. }
      | ExpressionKind::Or(expressions) => last(expressions),
      ExpressionKind::Call {
        arguments,
        function,
      } => usize::from(
        matches!(
          &function.kind,
          ExpressionKind::Variable(variable)
            if Rc::ptr_eq(variable, &self.variable)
        ) && arguments.len() == self.arguments.len()
          && arguments
            .iter()
            .all(|(argument, _)| *argument == Argument::Positional),
      ),
      ExpressionKind::If {
        otherwise, then, ..
      } => self.jumps(otherwise) + self.jumps(then),
      ExpressionKind::Let { body, .. } => self.jumps(body),
      ExpressionKind::Loop(named) if named.is_inline() => {
        self.jumps(&named.lambda.body)
      }
      ExpressionKind::Match { arms, .. } => {
        arms.iter().map(|(_, result)| self.jumps(result)).sum()
      }
      _ => 0,
    }
  }

  pub(crate) fn new(
    arguments: Vec<Expression>,
    lambda: Lambda,
    variable: Rc<Variable>,
  ) -> Self {
    Self {
      arguments,
      inline: OnceCell::new(),
      lambda,
      variable,
    }
  }
}
