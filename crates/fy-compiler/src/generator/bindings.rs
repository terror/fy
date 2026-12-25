use super::*;

impl<E: Environment> Generator<'_, E> {
  pub(super) fn bind(&mut self, pattern: Pattern) {
    if let Pattern::Variable(variable) = pattern {
      self.store(&variable);
      return;
    }

    let slot = self.slot();

    self.emit(Instruction::Store(slot));

    self.destructure(pattern, slot);
  }

  pub(super) fn block(
    &mut self,
    expressions: Vec<Expression>,
    variables: &[Rc<Variable>],
    position: Position,
  ) {
    self.temporary(|this| {
      this.declare(variables);

      for variable in variables.iter().filter(|variable| variable.is_boxed()) {
        this.emit(Instruction::Undefine(variable.slot()));
        this.emit(Instruction::Cell(variable.slot()));
      }

      this.sequence(expressions, position);
    });
  }

  pub(super) fn declare(&mut self, variables: &[Rc<Variable>]) {
    for variable in variables {
      let slot = self.slot();

      variable.slot.set(Some(slot));
    }
  }

  pub(super) fn label(&mut self, label: LabelParameter, slot: Slot) {
    if let Some(default) = label.default {
      self.emit(Instruction::Supplied(slot));

      let missing = self.jump_if_false(Operand::Stack);

      let end = self.jump(Instruction::Jump(Address::UNPATCHED));

      self.patch(missing);
      self.expression(default, Position::Value);
      self.emit(Instruction::Store(slot));
      self.patch(end);
    }

    self.parameter(Pattern::Variable(label.variable), slot);
  }

  pub(super) fn let_form(
    &mut self,
    bindings: Vec<(Pattern, Expression)>,
    body: Expression,
    position: Position,
  ) {
    self.temporary(|this| {
      for (pattern, value) in bindings {
        if let Pattern::Variable(variable) = &pattern
          && !variable.is_boxed()
        {
          let slot = this.next;

          this.assign(value, slot);
          this.declare(slice::from_ref(variable));
          this.live(variable);

          continue;
        }

        this.expression(value, Position::Value);
        this.declare(&pattern.variables());
        this.bind(pattern);
      }

      this.expression(body, position);
    });
  }

  pub(super) fn live(&mut self, variable: &Rc<Variable>) {
    if !self
      .live
      .iter()
      .any(|(other, _)| Rc::ptr_eq(other, variable))
    {
      self.live.push((variable.clone(), self.code.next()));
    }
  }

  pub(super) fn load(&mut self, variable: &Rc<Variable>) {
    let instruction = match self.captured(variable) {
      Some(capture) => Instruction::Capture(capture),
      None => Instruction::Load(variable.slot()),
    };

    self.emit(instruction);

    if variable.is_boxed() {
      self.emit(Instruction::Unbox(variable.name));
    }
  }

  pub(super) fn release(&mut self, next: Slot) {
    let end = self.code.next();

    self.variables.extend(
      self
        .live
        .extract_if(.., |(variable, _)| variable.slot().index() >= next.index())
        .map(|(variable, start)| Local {
          end,
          name: variable.name,
          slot: variable.slot(),
          start,
        }),
    );
  }

  pub(super) fn store(&mut self, variable: &Rc<Variable>) {
    let slot = variable.slot();

    if variable.is_boxed() && variable.hoisted {
      self.emit(Instruction::StoreCell(slot));
      self.live(variable);
      return;
    }

    self.emit(Instruction::Store(slot));

    if variable.is_boxed() {
      self.emit(Instruction::Cell(slot));
    }

    self.live(variable);
  }
}
