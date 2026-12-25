use super::*;

impl<E: Environment> Generator<'_, E> {
  pub(super) fn branch(&mut self, test: Expression) -> Vec<Jump> {
    let Expression { kind, span } = test;

    self.spanned(span, |this| match kind {
      ExpressionKind::And(expressions) if !expressions.is_empty() => {
        expressions
          .into_iter()
          .flat_map(|expression| this.branch(expression))
          .collect()
      }
      ExpressionKind::Binary {
        left,
        operator,
        right,
      } => {
        let (left, right) = this.temporary(|this| this.operands(*left, *right));

        vec![this.jump(Instruction::JumpUnless {
          left,
          operator,
          right,
          target: Address::UNPATCHED,
        })]
      }
      ExpressionKind::Or(mut expressions) if !expressions.is_empty() => {
        let last = expressions.pop().unwrap();

        let mut ends = Vec::new();

        for expression in expressions {
          let failures = this.branch(expression);
          ends.push(this.jump(Instruction::Jump(Address::UNPATCHED)));
          this.patch_all(failures);
        }

        let failures = this.branch(last);

        this.patch_all(ends);

        failures
      }
      ExpressionKind::Intrinsic {
        mut arguments,
        intrinsic: Intrinsic::Not,
      } => {
        let failures = this.branch(arguments.pop().unwrap());

        let end = this.jump(Instruction::Jump(Address::UNPATCHED));

        this.patch_all(failures);

        vec![end]
      }
      kind => {
        let operand =
          this.temporary(|this| this.operand(Expression { kind, span }));

        vec![this.jump_if_false(operand)]
      }
    })
  }

  pub(super) fn catch(
    &mut self,
    body: Expression,
    arms: Vec<(Pattern, Expression)>,
  ) {
    if arms.is_empty() {
      self.expression(body, Position::Value);
      return;
    }

    self.temporary(|this| {
      let handler = this.jump(Instruction::Handler(Address::UNPATCHED));

      this.expression(body, Position::Value);

      this.emit(Instruction::EndHandler);

      let end = this.jump(Instruction::Jump(Address::UNPATCHED));

      this.patch(handler);

      let slot = this.slot();

      this.emit(Instruction::Store(slot));

      let ends = this.arms(arms, slot, Position::Value);

      this.emit(Instruction::Load(slot));
      this.emit(Instruction::Raise);
      this.patch_all(ends);
      this.patch(end);
    });
  }

  pub(super) fn conditional(
    &mut self,
    test: Expression,
    then: Expression,
    otherwise: Expression,
    position: Position,
  ) {
    let failures = self.branch(test);

    let end = self.finish(then, position);

    self.patch_all(failures);
    let other = self.finish(otherwise, position);

    self.patch_all(end.into_iter().chain(other).collect());
  }

  pub(super) fn finally(
    &mut self,
    body: Expression,
    arms: Vec<(Pattern, Expression)>,
    finally: Expression,
  ) {
    self.temporary(|this| {
      let failed = this.slot();

      let result = this.slot();

      let handler = this.jump(Instruction::Handler(Address::UNPATCHED));

      this.catch(body, arms);

      this.emit(Instruction::EndHandler);
      this.emit(Instruction::Store(result));
      this.constant(&Literal::Boolean(false));

      let start = this.jump(Instruction::Jump(Address::UNPATCHED));

      this.patch(handler);
      this.emit(Instruction::Store(result));
      this.constant(&Literal::Boolean(true));
      this.patch(start);
      this.emit(Instruction::Store(failed));
      this.expression(finally, Position::Value);
      this.emit(Instruction::Pop);
      this.emit(Instruction::Load(result));
      this.emit(Instruction::Load(failed));

      let end = this.jump_if_false(Operand::Stack);

      this.emit(Instruction::Raise);
      this.patch(end);
    });
  }

  pub(super) fn for_loop(
    &mut self,
    pattern: Pattern,
    list: Expression,
    body: Expression,
  ) {
    self.temporary(|this| {
      this.expression(list, Position::Value);

      let rest = this.slot();

      this.emit(Instruction::Store(rest));

      this.declare(&pattern.variables());

      let start = this.code.next();

      this.emit(Instruction::Load(rest));

      let end = this.jump(Instruction::Iterate(Address::UNPATCHED));

      let first = this.slot();

      this.emit(Instruction::Store(first));
      this.emit(Instruction::Store(rest));
      this.destructure(pattern, first);
      this.effect(body);
      this.emit(Instruction::Loop(start));
      this.patch(end);
    });
  }

  pub(super) fn inline(&mut self, named: NamedLoop, position: Position) {
    let NamedLoop {
      arguments,
      lambda,
      variable,
      ..
    } = named;

    self.temporary(|this| {
      let slots = arguments
        .into_iter()
        .map(|argument| {
          let slot = this.next;

          this.assign(argument, slot);
          this.slot()
        })
        .collect::<Vec<Slot>>();

      this.loops.push((variable, this.code.next(), slots.clone()));

      for (pattern, slot) in lambda.positional.into_iter().zip(slots) {
        this.parameter(pattern, slot);
      }

      this.expression(*lambda.body, position);

      this.loops.pop();
    });
  }

  pub(super) fn jump(&mut self, instruction: Instruction) -> Jump {
    Jump::new(self.push(instruction))
  }

  pub(super) fn jump_if_false(&mut self, operand: Operand) -> Jump {
    self.jump(Instruction::JumpIfFalse {
      operand,
      target: Address::UNPATCHED,
    })
  }

  pub(super) fn logical(
    &mut self,
    expressions: Vec<Expression>,
    connective: Connective,
    position: Position,
  ) {
    let mut ends = Vec::new();

    let count = expressions.len();

    if count == 0 {
      self.constant(&Literal::Boolean(connective == Connective::And));
    }

    for (i, expression) in expressions.into_iter().enumerate() {
      let last = i + 1 == count;

      self
        .expression(expression, if last { position } else { Position::Value });

      if last {
        break;
      }

      self.emit(Instruction::Duplicate);

      let test = self.jump_if_false(Operand::Stack);

      if connective == Connective::And {
        ends.push(test);
      } else {
        ends.push(self.jump(Instruction::Jump(Address::UNPATCHED)));
        self.patch(test);
      }

      self.emit(Instruction::Pop);
    }

    self.patch_all(ends);
  }

  pub(super) fn named(&mut self, named: NamedLoop, position: Position) {
    if named.is_inline() {
      self.inline(named, position);
      return;
    }

    let NamedLoop {
      arguments,
      lambda,
      variable,
      ..
    } = named;

    let expression = |kind| Expression {
      kind,
      span: self.span,
    };

    let block = ExpressionKind::Block {
      expressions: vec![
        expression(ExpressionKind::Bind {
          pattern: Pattern::Variable(variable.clone()),
          value: expression(ExpressionKind::Lambda(lambda)).into(),
        }),
        expression(ExpressionKind::Call {
          arguments: arguments
            .into_iter()
            .map(|argument| (Argument::Positional, argument))
            .collect(),
          function: expression(ExpressionKind::Variable(variable.clone()))
            .into(),
        }),
      ],
      variables: vec![variable],
    };

    self.expression_kind(block, position);
  }

  pub(super) fn patch(&mut self, jump: Jump) {
    let end = self.code.next();

    *self.code[jump.address()].target_mut().unwrap() = end;
  }

  pub(super) fn patch_all(&mut self, jumps: Vec<Jump>) {
    for jump in jumps {
      self.patch(jump);
    }
  }
}
