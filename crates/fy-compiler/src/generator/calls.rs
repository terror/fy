use super::*;

impl<E: Environment> Generator<'_, E> {
  fn arguments(
    &mut self,
    arguments: Vec<(Argument, Expression)>,
    name: Option<NameId>,
  ) -> CallId {
    let (shape, arguments): (Vec<Argument>, Vec<Expression>) =
      arguments.into_iter().unzip();

    for argument in arguments {
      self.expression(argument, Position::Value);
    }

    self.calls.push(CallShape {
      arguments: shape,
      name,
    })
  }

  pub(super) fn call(
    &mut self,
    arguments: Vec<(Argument, Expression)>,
    function: Expression,
    position: Position,
  ) {
    if let ExpressionKind::Variable(variable) = &function.kind
      && let Some((_, start, slots)) = self
        .loops
        .iter()
        .find(|(other, _, _)| Rc::ptr_eq(other, variable))
        .cloned()
    {
      let arguments = arguments
        .into_iter()
        .map(|(_, argument)| argument)
        .collect();

      self.assign_all(arguments, &slots);
      self.emit(Instruction::Loop(start));

      return;
    }

    self.expression(function, Position::Value);

    let count = arguments.len();

    let shape = self.arguments(arguments, None);

    let simple = self.calls[shape].is_simple();

    if simple {
      self.calls.pop();
    }

    self.emit(match (simple, position) {
      (false, Position::Value) => Instruction::CallWith(shape),
      (false, Position::Tail) => Instruction::TailCallWith(shape),
      (true, Position::Value) => Instruction::Call(count),
      (true, Position::Tail) => Instruction::TailCall(count),
    });
  }

  pub(super) fn closure(&mut self, lambda: Lambda) {
    let captures = self.closure_captures(&lambda.captures);

    let prototype = Self::prototype(
      self.environment,
      lambda,
      captures,
      &self.script,
      Position::Tail,
    );

    self.emit(Instruction::Closure(prototype));
  }

  fn closure_captures(
    &self,
    captures: &[Rc<Variable>],
  ) -> Table<CaptureId, Capture> {
    captures
      .iter()
      .map(|variable| match self.captured(variable) {
        Some(capture) => Capture::Capture(capture),
        None => Capture::Slot(variable.slot()),
      })
      .collect()
  }

  pub(super) fn invoke(
    &mut self,
    arguments: Vec<(Argument, Expression)>,
    name: NameId,
    object: Expression,
    position: Position,
  ) {
    self.expression(object, Position::Value);

    let shape = self.arguments(arguments, Some(name));

    self.emit(if position == Position::Tail {
      Instruction::TailInvoke(shape)
    } else {
      Instruction::Invoke(shape)
    });
  }

  pub(super) fn list(&mut self, items: Vec<(Argument, Expression)>) {
    let count = items.len();

    let shape = self.arguments(items, None);

    if self.calls[shape].is_simple() {
      self.calls.pop();
      self.emit(Instruction::List(count));
    } else {
      self.emit(Instruction::ListWith(shape));
    }
  }
}
