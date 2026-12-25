use super::*;

#[derive(Debug)]
pub(crate) struct Expression {
  pub(crate) kind: ExpressionKind,
  pub(crate) span: Span,
}

impl Expression {
  pub(crate) fn children(&self) -> Vec<&Expression> {
    let mut children = Vec::<&Expression>::new();

    match &self.kind {
      ExpressionKind::Access { object, .. } => children.push(object),
      ExpressionKind::And(expressions)
      | ExpressionKind::Interpolate(expressions)
      | ExpressionKind::Or(expressions) => children.extend(expressions),
      ExpressionKind::Assign { value, .. }
      | ExpressionKind::AssignGlobal { value, .. }
      | ExpressionKind::Define { value, .. }
      | ExpressionKind::Test { value, .. } => children.push(value),
      ExpressionKind::AssignField { object, value, .. } => {
        children.push(object);
        children.push(value);
      }
      ExpressionKind::Binary { left, right, .. } => {
        children.push(left);
        children.push(right);
      }
      ExpressionKind::Bind { pattern, value } => {
        children.extend(pattern.expressions());
        children.push(value);
      }
      ExpressionKind::Block { expressions, .. } => {
        children.extend(expressions);
      }
      ExpressionKind::Call {
        arguments,
        function,
      } => {
        children.push(function);
        children.extend(arguments.iter().map(|(_, value)| value));
      }
      ExpressionKind::Constant(_)
      | ExpressionKind::Global(_)
      | ExpressionKind::Variable(_) => {}
      ExpressionKind::Fold { arguments, .. } => children.extend(arguments),
      ExpressionKind::For {
        body,
        list,
        pattern,
      } => {
        children.extend(pattern.expressions());
        children.push(list);
        children.push(body);
      }
      ExpressionKind::If {
        otherwise,
        test,
        then,
      } => {
        children.push(test);
        children.push(then);
        children.push(otherwise);
      }
      ExpressionKind::Instance { fields, .. } => children.extend(fields),
      ExpressionKind::Intrinsic { arguments, .. } => {
        children.extend(arguments);
      }
      ExpressionKind::Invoke {
        arguments, object, ..
      } => {
        children.push(object);
        children.extend(arguments.iter().map(|(_, value)| value));
      }
      ExpressionKind::Lambda(lambda) => Self::lambda(lambda, &mut children),
      ExpressionKind::Let { bindings, body } => {
        for (pattern, value) in bindings {
          children.extend(pattern.expressions());
          children.push(value);
        }

        children.push(body);
      }
      ExpressionKind::List(items) => {
        children.extend(items.iter().map(|(_, value)| value));
      }
      ExpressionKind::Loop(named) => {
        children.extend(&named.arguments);
        Self::lambda(&named.lambda, &mut children);
      }
      ExpressionKind::Map(entries) => {
        children.extend(entries.iter().map(|(_, value)| value));
      }
      ExpressionKind::Match { arms, value } => {
        children.push(value);

        for (pattern, result) in arms {
          children.extend(pattern.expressions());
          children.push(result);
        }
      }
      ExpressionKind::Structure { constructor, .. } => {
        Self::lambda(constructor, &mut children);
      }
      ExpressionKind::Try {
        body,
        catch,
        finally,
      } => {
        children.push(body);

        for (pattern, result) in catch {
          children.extend(pattern.expressions());
          children.push(result);
        }

        if let Some(finally) = finally {
          children.push(finally);
        }
      }
      ExpressionKind::While { body, test } => {
        children.push(test);
        children.push(body);
      }
      ExpressionKind::With { entries, object } => {
        children.push(object);
        children.extend(entries.iter().map(|(_, value)| value));
      }
    }

    children
  }

  fn lambda<'a>(lambda: &'a Lambda, children: &mut Vec<&'a Expression>) {
    children.push(&lambda.body);

    children.extend(
      lambda
        .labels
        .iter()
        .filter_map(|label| label.default.as_ref()),
    );

    for pattern in &lambda.positional {
      children.extend(pattern.expressions());
    }

    if let Some(rest) = &lambda.rest {
      children.extend(rest.expressions());
    }
  }

  pub(crate) fn nil(span: Span) -> Self {
    Self {
      kind: ExpressionKind::Constant(Literal::Nil),
      span,
    }
  }
}
