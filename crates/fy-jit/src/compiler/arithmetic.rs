use super::*;

impl Compiler<'_> {
  fn are_floats(&mut self, left: Value, right: Value) -> Value {
    let left = self.is_float(left);
    let right = self.is_float(right);

    self.builder.ins().band(left, right)
  }

  fn are_integers(&mut self, left: Value, right: Value) -> Value {
    match (
      self.integers.contains_key(&left),
      self.integers.contains_key(&right),
    ) {
      (false, true) => self.is_tagged(left, self.layout.integer),
      (true, false) => self.is_tagged(right, self.layout.integer),
      _ => {
        let left = self.is_tagged(left, self.layout.integer);
        let right = self.is_tagged(right, self.layout.integer);

        self.builder.ins().band(left, right)
      }
    }
  }

  pub(super) fn binary(
    &mut self,
    operator: Operator,
    left: Value,
    right: Value,
  ) -> Value {
    if let Some(condition) = self.compare(operator, left, right) {
      return self.boolean(condition);
    }

    if operator == Operator::Divide
      || Self::has_floats(operator)
        && (self.floats.contains_key(&left) || self.floats.contains_key(&right))
    {
      let left = self.widen(left);
      let right = self.widen(right);

      return self.float(operator, left, right);
    }

    let done = self.block();

    let result = self.builder.append_block_param(done, I64);

    let integers = self.block();
    let other = self.block();
    let slow = self.block();

    self.builder.set_cold_block(slow);

    let condition = self.are_integers(left, right);

    self.branch(condition, integers, other);

    let known = (self.floats.clone(), self.integers.clone());

    self.continue_in(integers);

    let value = self.integer(operator, left, right, slow);

    self.builder.ins().jump(done, &[value.into()]);

    self.continue_in(other);

    (self.floats, self.integers) = known.clone();

    if Self::has_floats(operator) {
      let floats = self.block();

      let condition = self.are_floats(left, right);

      self.branch(condition, floats, slow);
      self.continue_in(floats);

      let left = self.unboxed(left);
      let right = self.unboxed(right);

      let value = self.float(operator, left, right);

      self.builder.ins().jump(done, &[value.into()]);
    } else {
      self.builder.ins().jump(slow, &[]);
    }

    self.continue_in(slow);

    let value = self.call_leaf(left, right, false);

    self.builder.ins().jump(done, &[value.into()]);

    (self.floats, self.integers) = known;

    self.continue_in(done);

    result
  }

  pub(super) fn compare(
    &mut self,
    operator: Operator,
    left: Value,
    right: Value,
  ) -> Option<Value> {
    let (float, integer) = match operator {
      Operator::Equal => (None, IntCC::Equal),
      Operator::Greater => {
        (Some(FloatCC::GreaterThan), IntCC::SignedGreaterThan)
      }
      Operator::GreaterOrEqual => (
        Some(FloatCC::GreaterThanOrEqual),
        IntCC::SignedGreaterThanOrEqual,
      ),
      Operator::Less => (Some(FloatCC::LessThan), IntCC::SignedLessThan),
      Operator::LessOrEqual => {
        (Some(FloatCC::LessThanOrEqual), IntCC::SignedLessThanOrEqual)
      }
      Operator::Add
      | Operator::Divide
      | Operator::Multiply
      | Operator::Quotient
      | Operator::Remainder
      | Operator::Subtract => return None,
    };

    if operator == Operator::Equal
      && (self.immediates.contains_key(&left)
        || self.immediates.contains_key(&right))
    {
      return Some(self.builder.ins().icmp(IntCC::Equal, left, right));
    }

    let done = self.block();

    let result = self.builder.append_block_param(done, I8);

    let integers = self.block();
    let other = self.block();
    let slow = self.block();

    let condition = self.are_integers(left, right);

    self.branch(condition, integers, other);

    self.continue_in(integers);

    let shifted =
      [left, right].map(|value| self.builder.ins().ishl_imm_u(value, 16));

    let condition = self.builder.ins().icmp(integer, shifted[0], shifted[1]);

    self.builder.ins().jump(done, &[condition.into()]);

    self.continue_in(other);

    if let Some(float) = float {
      let floats = self.block();

      let condition = self.are_floats(left, right);

      self.branch(condition, floats, slow);
      self.continue_in(floats);

      let [left, right] = [left, right].map(|value| {
        self.builder.ins().bitcast(F64, MemFlagsData::new(), value)
      });

      let condition = self.builder.ins().fcmp(float, left, right);

      self.builder.ins().jump(done, &[condition.into()]);
    } else {
      self.builder.ins().jump(slow, &[]);
    }

    self.continue_in(slow);

    let value = self.call_leaf(left, right, false);

    let condition = self.is(value, self.layout.yes);

    self.builder.ins().jump(done, &[condition.into()]);

    self.continue_in(done);

    Some(result)
  }

  fn float(&mut self, operator: Operator, left: Value, right: Value) -> Value {
    let value = match operator {
      Operator::Add => self.builder.ins().fadd(left, right),
      Operator::Divide => {
        let zero = self.builder.ins().f64const(0.0);

        let divides = self.builder.ins().fcmp(FloatCC::NotEqual, right, zero);

        self.guard(divides);

        self.builder.ins().fdiv(left, right)
      }
      Operator::Multiply => self.builder.ins().fmul(left, right),
      Operator::Subtract => self.builder.ins().fsub(left, right),
      _ => unreachable!("{operator:?} has no floats"),
    };

    let bits = self.builder.ins().bitcast(I64, MemFlagsData::new(), value);

    let ordered = self.builder.ins().fcmp(FloatCC::Ordered, value, value);

    let nan = self.immediate(self.layout.nan);

    let boxed = self.builder.ins().select(ordered, bits, nan);

    self.floats.insert(boxed, value);

    boxed
  }

  fn has_floats(operator: Operator) -> bool {
    matches!(
      operator,
      Operator::Add | Operator::Multiply | Operator::Subtract
    )
  }

  fn integer(
    &mut self,
    operator: Operator,
    left: Value,
    right: Value,
    slow: Block,
  ) -> Value {
    let [left, right] =
      [left, right].map(|value| self.builder.ins().ishl_imm_u(value, 16));

    let (value, overflow) = match operator {
      Operator::Add => self.builder.ins().sadd_overflow(left, right),
      Operator::Multiply => {
        let left = self.builder.ins().sshr_imm_u(left, 16);
        self.builder.ins().smul_overflow(left, right)
      }
      Operator::Quotient | Operator::Remainder => {
        let left = self.builder.ins().sshr_imm_u(left, 16);
        let right = self.builder.ins().sshr_imm_u(right, 16);

        let positive =
          self
            .builder
            .ins()
            .icmp_imm_s(IntCC::SignedGreaterThan, right, 0);

        let next = self.block();

        self.branch(positive, next, slow);
        self.continue_in(next);

        let remainder = self.builder.ins().srem(left, right);

        let negative =
          self
            .builder
            .ins()
            .icmp_imm_s(IntCC::SignedLessThan, remainder, 0);

        let value = if operator == Operator::Remainder {
          let fixed = self.builder.ins().iadd(remainder, right);
          self.builder.ins().select(negative, fixed, remainder)
        } else {
          let quotient = self.builder.ins().sdiv(left, right);
          let lower = self.builder.ins().iadd_imm_s(quotient, -1);
          self.builder.ins().select(negative, lower, quotient)
        };

        let shifted = self.builder.ins().ishl_imm_u(value, 16);

        return self.tagged(shifted);
      }
      Operator::Subtract => self.builder.ins().ssub_overflow(left, right),
      _ => unreachable!("{operator:?} is not integer arithmetic"),
    };

    let next = self.block();

    self.branch(overflow, slow, next);
    self.continue_in(next);

    self.tagged(value)
  }

  fn is_float(&mut self, value: Value) -> Value {
    let limit = self.immediate(self.layout.constant << 48);

    self
      .builder
      .ins()
      .icmp(IntCC::UnsignedLessThan, value, limit)
  }

  pub(super) fn shifted(&mut self, value: Value) -> Value {
    if let Some(shifted) = self.integers.get(&value) {
      return *shifted;
    }

    let shifted = self.builder.ins().ishl_imm_u(value, 16);

    self.integers.insert(value, shifted);

    shifted
  }

  fn tagged(&mut self, shifted: Value) -> Value {
    let payload = self.builder.ins().ushr_imm_u(shifted, 16);

    let tag = self.immediate(self.layout.integer << 48);

    self.builder.ins().bor(payload, tag)
  }

  pub(super) fn unboxed(&mut self, value: Value) -> Value {
    if let Some(float) = self.floats.get(&value) {
      return *float;
    }

    let float = self.builder.ins().bitcast(F64, MemFlagsData::new(), value);

    self.floats.insert(value, float);

    float
  }

  fn widen(&mut self, value: Value) -> Value {
    if self.floats.contains_key(&value) {
      return self.unboxed(value);
    }

    let done = self.block();

    let result = self.builder.append_block_param(done, F64);

    let float = self.block();
    let other = self.block();

    let condition = self.is_float(value);

    self.branch(condition, float, other);

    self.continue_in(float);

    let unboxed = self.builder.ins().bitcast(F64, MemFlagsData::new(), value);

    self.builder.ins().jump(done, &[unboxed.into()]);

    self.continue_in(other);

    let integer = self.is_tagged(value, self.layout.integer);

    self.guard(integer);

    let shifted = self.builder.ins().ishl_imm_u(value, 16);
    let integer = self.builder.ins().sshr_imm_u(shifted, 16);
    let converted = self.builder.ins().fcvt_from_sint(F64, integer);

    self.builder.ins().jump(done, &[converted.into()]);

    self.continue_in(done);

    result
  }
}
