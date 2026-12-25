use super::*;

impl Vm {
  pub(crate) fn binary(
    &mut self,
    operator: Operator,
    left: Value,
    right: Value,
  ) -> Result<Value> {
    match Self::fast(operator, left, right) {
      Some(value) => Ok(value),
      None => self.binary_slow(operator, left, right),
    }
  }

  pub(super) fn binary_slow(
    &mut self,
    operator: Operator,
    left: Value,
    right: Value,
  ) -> Result<Value> {
    if matches!(operator, Operator::Quotient | Operator::Remainder) {
      let operand = |value| match self.number(value) {
        Some(Number::Integer(value)) => Ok(value),
        _ => Err(self.kind_error(Kind::Integer, value)),
      };

      let (left, right) = (operand(left)?, operand(right)?);

      ensure!(right != 0, error::DivisionByZero);

      let value = if operator == Operator::Quotient {
        left.checked_div_euclid(right).context(error::Overflow)?
      } else {
        left.checked_rem_euclid(right).unwrap_or_default()
      };

      return Ok(self.integer(value));
    }

    if operator == Operator::Equal {
      return Ok(Value::boolean(self.equal(left, right)?));
    }

    let compares = matches!(
      operator,
      Operator::Greater
        | Operator::GreaterOrEqual
        | Operator::Less
        | Operator::LessOrEqual
    );

    if compares
      && let (Some(left), Some(right)) =
        (self.string_value(left), self.string_value(right))
    {
      return Ok(Value::boolean(Self::matches(
        operator,
        Some(left.cmp(right)),
      )));
    }

    let operand = |value| {
      self.number(value).with_context(|| error::UnexpectedKind {
        actual: self.kind(value),
        expected: Kind::Number,
      })
    };

    let (left, right) = (operand(left)?, operand(right)?);

    if compares {
      return Ok(Value::boolean(Self::matches(operator, left.compare(right))));
    }

    if operator == Operator::Divide {
      ensure! {
        right.to_float() != 0.0,
        error::DivisionByZero,
      }

      return Ok(Value::float(left.to_float() / right.to_float()));
    }

    if let (Number::Integer(left), Number::Integer(right)) = (left, right) {
      let value = match operator {
        Operator::Add => left.checked_add(right),
        Operator::Multiply => left.checked_mul(right),
        _ => left.checked_sub(right),
      }
      .context(error::Overflow)?;

      return Ok(self.integer(value));
    }

    let (left, right) = (left.to_float(), right.to_float());

    Ok(Value::float(match operator {
      Operator::Add => left + right,
      Operator::Multiply => left * right,
      _ => left - right,
    }))
  }

  #[inline]
  pub(super) fn fast(
    operator: Operator,
    left: Value,
    right: Value,
  ) -> Option<Value> {
    if let (Some(a), Some(b)) = (left.as_integer(), right.as_integer()) {
      return match operator {
        Operator::Add => Value::integer(a + b),
        Operator::Equal => Some(Value::boolean(a == b)),
        Operator::Greater => Some(Value::boolean(a > b)),
        Operator::GreaterOrEqual => Some(Value::boolean(a >= b)),
        Operator::Less => Some(Value::boolean(a < b)),
        Operator::LessOrEqual => Some(Value::boolean(a <= b)),
        Operator::Multiply => Value::integer(a.checked_mul(b)?),
        Operator::Quotient if b > 0 => Value::integer(a.div_euclid(b)),
        Operator::Remainder if b > 0 => Value::integer(a.rem_euclid(b)),
        Operator::Subtract => Value::integer(a - b),
        Operator::Divide | Operator::Quotient | Operator::Remainder => None,
      };
    }

    let (a, b) = (left.as_float()?, right.as_float()?);

    match operator {
      Operator::Add => Some(Value::float(a + b)),
      Operator::Greater => Some(Value::boolean(a > b)),
      Operator::GreaterOrEqual => Some(Value::boolean(a >= b)),
      Operator::Less => Some(Value::boolean(a < b)),
      Operator::LessOrEqual => Some(Value::boolean(a <= b)),
      Operator::Multiply => Some(Value::float(a * b)),
      Operator::Subtract => Some(Value::float(a - b)),
      Operator::Divide
      | Operator::Equal
      | Operator::Quotient
      | Operator::Remainder => None,
    }
  }

  fn matches(operator: Operator, ordering: Option<Ordering>) -> bool {
    ordering.is_some_and(|ordering| match operator {
      Operator::Greater => ordering.is_gt(),
      Operator::GreaterOrEqual => ordering.is_ge(),
      Operator::Less => ordering.is_lt(),
      Operator::LessOrEqual => ordering.is_le(),
      Operator::Add
      | Operator::Divide
      | Operator::Equal
      | Operator::Multiply
      | Operator::Quotient
      | Operator::Remainder
      | Operator::Subtract => {
        unreachable!("only ordering operators compare")
      }
    })
  }
}
