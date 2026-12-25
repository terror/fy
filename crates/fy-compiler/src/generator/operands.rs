use super::*;

impl<E: Environment> Generator<'_, E> {
  pub(super) fn assign(&mut self, expression: Expression, slot: Slot) {
    self.temporary(|this| {
      this.locals = this.locals.max(slot.next().index());

      let Some(to) = Short::new(slot) else {
        this.expression(expression, Position::Value);
        this.emit(Instruction::Store(slot));
        return;
      };

      let Expression { kind, span } = expression;

      this.spanned(span, |this| match kind {
        ExpressionKind::Binary {
          left,
          operator,
          right,
        } => this.binary(*left, operator, *right, Target::Local(to)),
        ExpressionKind::Fold {
          arguments,
          operator,
        } => this.fold(arguments, operator, Target::Local(to)),
        ExpressionKind::Intrinsic {
          arguments,
          intrinsic,
        } => this.intrinsic(arguments, intrinsic, Target::Local(to)),
        kind => {
          let from = match kind {
            ExpressionKind::Constant(_) => {
              this.operand(Expression { kind, span })
            }
            ExpressionKind::Variable(ref variable)
              if this.is_local(variable) =>
            {
              this.operand(Expression { kind, span })
            }
            kind => {
              this.expression_kind(kind, Position::Value);
              Operand::Stack
            }
          };

          this.emit(Instruction::Move { from, to });
        }
      });
    });
  }

  pub(super) fn assign_all(
    &mut self,
    arguments: Vec<Expression>,
    slots: &[Slot],
  ) {
    self.temporary(|this| {
      let mut moves = Vec::new();

      let last = slots.last().copied();

      for (argument, slot) in arguments.into_iter().zip(slots) {
        if let ExpressionKind::Variable(variable) = &argument.kind
          && !variable.assigned.get()
          && this.is_local(variable)
          && variable.slot() == *slot
        {
          continue;
        }

        if last == Some(*slot) {
          this.assign(argument, *slot);
          break;
        }

        let temporary = this.next;

        this.assign(argument, temporary);

        this.slot();

        moves.push((temporary, *slot));
      }

      for (temporary, slot) in moves {
        if let Some(to) = Short::new(slot) {
          let from = this.local(temporary);
          this.emit(Instruction::Move { from, to });
        } else {
          this.emit(Instruction::Load(temporary));
          this.emit(Instruction::Store(slot));
        }
      }
    });
  }

  pub(super) fn binary(
    &mut self,
    left: Expression,
    operator: Operator,
    right: Expression,
    to: Target,
  ) {
    let (left, right) = self.temporary(|this| this.operands(left, right));

    self.emit(Instruction::Binary {
      left,
      operator,
      right,
      to,
    });
  }

  pub(super) fn fold(
    &mut self,
    arguments: Vec<Expression>,
    operator: Operator,
    to: Target,
  ) {
    self.temporary(|this| {
      let mut terms = arguments
        .into_iter()
        .map(|argument| this.term(argument))
        .collect::<Vec<Term>>();

      let last = terms.pop().unwrap();

      let total = this.slot();

      let mut terms = terms.into_iter();

      let mut left = terms.next().unwrap();

      for right in terms {
        let to = Short::new(total).map_or(Target::Stack, Target::Local);

        this.step(left, operator, right, to);

        if let Target::Stack = to {
          this.emit(Instruction::Store(total));
        }

        left = Term::Slot(total);
      }

      this.step(left, operator, last, to);
    });
  }

  pub(super) fn intrinsic(
    &mut self,
    arguments: Vec<Expression>,
    intrinsic: Intrinsic,
    to: Target,
  ) {
    let (left, right) = self.temporary(|this| {
      let mut arguments = arguments.into_iter();

      let left = arguments.next().unwrap();

      if let Some(right) = arguments.next() {
        this.operands(left, right)
      } else {
        let operand = this.operand(left);
        (operand, operand)
      }
    });

    self.emit(Instruction::Intrinsic {
      intrinsic,
      left,
      right,
      to,
    });
  }

  pub(super) fn is_local(&self, variable: &Rc<Variable>) -> bool {
    !variable.is_boxed() && self.captured(variable).is_none()
  }

  pub(super) fn local(&mut self, slot: Slot) -> Operand {
    if let Some(slot) = Short::new(slot) {
      Operand::Local(slot)
    } else {
      self.emit(Instruction::Load(slot));
      Operand::Stack
    }
  }

  pub(super) fn operand(&mut self, expression: Expression) -> Operand {
    match expression.kind {
      ExpressionKind::Constant(literal) => {
        let constant = self.environment.constant(&literal);

        self.operand_constant(constant)
      }
      ExpressionKind::Variable(variable) if self.is_local(&variable) => {
        self.local(variable.slot())
      }
      ExpressionKind::Binary { .. }
      | ExpressionKind::Fold { .. }
      | ExpressionKind::Intrinsic { .. }
        if Short::new(self.next).is_some() =>
      {
        let slot = self.next;

        self.assign(expression, slot);

        self.slot();

        self.local(slot)
      }
      _ => {
        self.expression(expression, Position::Value);
        Operand::Stack
      }
    }
  }

  pub(super) fn operand_constant(&mut self, constant: ConstantId) -> Operand {
    if let Some(constant) = Short::new(constant) {
      Operand::Constant(constant)
    } else {
      self.emit(Instruction::Constant(constant));
      Operand::Stack
    }
  }

  pub(super) fn operands(
    &mut self,
    left: Expression,
    right: Expression,
  ) -> (Operand, Operand) {
    let simple = match &right.kind {
      ExpressionKind::Constant(_) => true,
      ExpressionKind::Variable(variable) => self.is_local(variable),
      _ => false,
    } && self.next.index() < Self::MAX_OPERAND;

    let direct = match &left.kind {
      ExpressionKind::Variable(variable) => !variable.assigned.get(),
      _ => true,
    } && self.next.index() < Self::MAX_OPERAND;

    let left = if simple || direct {
      self.operand(left)
    } else {
      self.expression(left, Position::Value);
      Operand::Stack
    };

    (left, self.operand(right))
  }

  fn step(&mut self, left: Term, operator: Operator, right: Term, to: Target) {
    let left = self.term_operand(left);
    let right = self.term_operand(right);

    self.emit(Instruction::Binary {
      left,
      operator,
      right,
      to,
    });
  }

  fn term(&mut self, expression: Expression) -> Term {
    match &expression.kind {
      ExpressionKind::Constant(literal) => {
        Term::Constant(self.environment.constant(literal))
      }
      ExpressionKind::Variable(variable)
        if !variable.assigned.get() && self.is_local(variable) =>
      {
        Term::Slot(variable.slot())
      }
      _ => {
        let slot = self.next;

        self.assign(expression, slot);

        Term::Slot(self.slot())
      }
    }
  }

  fn term_operand(&mut self, term: Term) -> Operand {
    match term {
      Term::Constant(constant) => self.operand_constant(constant),
      Term::Slot(slot) => self.local(slot),
    }
  }
}
