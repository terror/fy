use super::*;

pub(crate) struct Generator<'a, E> {
  calls: Vec<CallShape>,
  captures: Vec<Rc<Variable>>,
  code: Vec<Instruction>,
  entries: Vec<Vec<MapEntry>>,
  environment: &'a mut E,
  locals: usize,
  loops: Vec<(Rc<Variable>, usize, Vec<usize>)>,
  next: usize,
  script: Rc<Script>,
  span: Span,
  spans: Vec<Span>,
}

impl<'a, E: Environment> Generator<'a, E> {
  const MAX_OPERAND: usize = 1 << 15;

  fn arguments(
    &mut self,
    arguments: Vec<(Argument, Expression)>,
    name: Option<usize>,
  ) -> usize {
    let (shape, arguments): (Vec<Argument>, Vec<Expression>) =
      arguments.into_iter().unzip();

    for argument in arguments {
      self.expression(argument, false);
    }

    self.calls.push(CallShape {
      arguments: shape,
      name,
    });

    self.calls.len() - 1
  }

  fn arms(
    &mut self,
    arms: Vec<(Pattern, Expression)>,
    slot: usize,
    tail: bool,
  ) -> Vec<usize> {
    arms
      .into_iter()
      .filter_map(|(pattern, result)| {
        let next = self.next;

        self.declare(&pattern.variables());

        let mut failures = Vec::new();

        self.pattern(pattern, slot, &mut failures);

        let end = self.finish(result, tail);

        self.patch_all(failures);

        self.next = next;

        end
      })
      .collect()
  }

  fn assign(&mut self, expression: Expression, slot: usize) {
    let next = self.next;

    self.locals = self.locals.max(slot + 1);

    let Ok(to) = u16::try_from(slot) else {
      self.expression(expression, false);
      self.emit(Instruction::Store(slot));
      return;
    };

    let Expression { kind, span } = expression;

    let outer = mem::replace(&mut self.span, span);

    match kind {
      ExpressionKind::Binary {
        left,
        operator,
        right,
      } => self.binary(*left, operator, *right, Target::Local(to)),
      ExpressionKind::Intrinsic {
        arguments,
        intrinsic,
      } => self.intrinsic(arguments, intrinsic, Target::Local(to)),
      kind => {
        let from = match kind {
          ExpressionKind::Constant(_) => {
            self.operand(Expression { kind, span })
          }
          ExpressionKind::Variable(ref variable) if self.is_local(variable) => {
            self.operand(Expression { kind, span })
          }
          kind => {
            self.expression_kind(kind, false);
            Operand::Stack
          }
        };

        self.emit(Instruction::Move { from, to });
      }
    }

    self.span = outer;

    self.next = next;
  }

  fn assign_all(&mut self, arguments: Vec<Expression>, slots: &[usize]) {
    let next = self.next;

    let mut moves = Vec::new();

    let last = slots.last().copied();

    for (argument, slot) in arguments.into_iter().zip(slots) {
      if let ExpressionKind::Variable(variable) = &argument.kind
        && !variable.assigned.get()
        && self.is_local(variable)
        && variable.slot.get() == *slot
      {
        continue;
      }

      if last == Some(*slot) {
        self.assign(argument, *slot);
        break;
      }

      let temporary = self.next;

      self.assign(argument, temporary);

      self.slot();

      moves.push((temporary, *slot));
    }

    for (temporary, slot) in moves {
      if let Ok(to) = u16::try_from(slot) {
        let from = self.local(temporary);
        self.emit(Instruction::Move { from, to });
      } else {
        self.emit(Instruction::Load(temporary));
        self.emit(Instruction::Store(slot));
      }
    }

    self.next = next;
  }

  fn binary(
    &mut self,
    left: Expression,
    operator: Operator,
    right: Expression,
    to: Target,
  ) {
    let next = self.next;

    let (left, right) = self.operands(left, right);

    self.next = next;

    self.emit(Instruction::Binary {
      left,
      operator,
      right,
      to,
    });
  }

  fn bind(&mut self, pattern: Pattern) {
    if let Pattern::Variable(variable) = pattern {
      self.store(&variable);
      return;
    }

    let slot = self.slot();

    self.emit(Instruction::Store(slot));

    self.destructure(pattern, slot);
  }

  fn branch(&mut self, test: Expression) -> Vec<usize> {
    let Expression { kind, span } = test;

    let outer = mem::replace(&mut self.span, span);

    let failures = match kind {
      ExpressionKind::And(expressions) if !expressions.is_empty() => {
        expressions
          .into_iter()
          .flat_map(|expression| self.branch(expression))
          .collect()
      }
      ExpressionKind::Binary {
        left,
        operator,
        right,
      } => {
        let next = self.next;

        let (left, right) = self.operands(*left, *right);

        self.next = next;

        vec![self.emit(Instruction::JumpUnless {
          left,
          operator,
          right,
          target: 0,
        })]
      }
      ExpressionKind::Or(mut expressions) if !expressions.is_empty() => {
        let last = expressions.pop().unwrap();

        let mut ends = Vec::new();

        for expression in expressions {
          let failures = self.branch(expression);
          ends.push(self.emit(Instruction::Jump(0)));
          self.patch_all(failures);
        }

        let failures = self.branch(last);

        self.patch_all(ends);

        failures
      }
      ExpressionKind::Intrinsic {
        mut arguments,
        intrinsic: Intrinsic::Not,
      } => {
        let failures = self.branch(arguments.pop().unwrap());

        let end = self.emit(Instruction::Jump(0));

        self.patch_all(failures);

        vec![end]
      }
      kind => {
        let next = self.next;

        let operand = self.operand(Expression { kind, span });

        self.next = next;

        vec![self.jump_if_false(operand)]
      }
    };

    self.span = outer;

    failures
  }

  fn captured(&self, variable: &Rc<Variable>) -> Option<usize> {
    self
      .captures
      .iter()
      .position(|capture| Rc::ptr_eq(capture, variable))
  }

  fn catch(&mut self, body: Expression, arms: Vec<(Pattern, Expression)>) {
    if arms.is_empty() {
      self.expression(body, false);
      return;
    }

    let next = self.next;

    let handler = self.emit(Instruction::Handler(0));

    self.expression(body, false);

    self.emit(Instruction::EndHandler);

    let end = self.emit(Instruction::Jump(0));

    self.patch(handler);

    let slot = self.slot();

    self.emit(Instruction::Store(slot));

    let ends = self.arms(arms, slot, false);

    self.emit(Instruction::Load(slot));
    self.emit(Instruction::Raise);
    self.patch_all(ends);
    self.patch(end);

    self.next = next;
  }

  fn closure_captures(&self, captures: &[Rc<Variable>]) -> Vec<Capture> {
    captures
      .iter()
      .map(|variable| match self.captured(variable) {
        Some(capture) => Capture::Capture(capture),
        None => Capture::Slot(variable.slot.get()),
      })
      .collect()
  }

  fn constant(&mut self, literal: &Literal) {
    let constant = self.environment.constant(literal);

    self.emit(Instruction::Constant(constant));
  }

  fn declare(&mut self, variables: &[Rc<Variable>]) {
    for variable in variables {
      let slot = self.slot();

      variable.slot.set(slot);
    }
  }

  fn destructure(&mut self, pattern: Pattern, slot: usize) {
    let mut failures = Vec::new();

    self.pattern(pattern, slot, &mut failures);

    if failures.is_empty() {
      return;
    }

    let end = self.emit(Instruction::Jump(0));

    self.patch_all(failures);

    self.emit(Instruction::NoMatch(slot));

    self.patch(end);
  }

  fn effect(&mut self, expression: Expression) {
    let Expression { kind, span } = expression;

    let outer = mem::replace(&mut self.span, span);

    self.effect_kind(kind);

    self.span = outer;
  }

  fn effect_kind(&mut self, kind: ExpressionKind) {
    match kind {
      ExpressionKind::Assign { value, variable } => {
        if self.is_local(&variable) {
          self.assign(*value, variable.slot.get());
          return;
        }

        self.expression(*value, false);

        self.emit(match self.captured(&variable) {
          Some(capture) => Instruction::StoreCapture(capture),
          None => Instruction::StoreCell(variable.slot.get()),
        });
      }
      ExpressionKind::Bind { pattern, value } => {
        if let Pattern::Variable(variable) = &pattern
          && !variable.is_boxed()
        {
          self.assign(*value, variable.slot.get());
          return;
        }

        self.expression(*value, false);
        self.bind(pattern);
      }
      ExpressionKind::Constant(_) => {}
      ExpressionKind::For {
        body,
        list,
        pattern,
      } => {
        let next = self.next;

        self.expression(*list, false);

        let rest = self.slot();

        self.emit(Instruction::Store(rest));

        self.declare(&pattern.variables());

        let start = self.code.len();

        self.emit(Instruction::Load(rest));

        let end = self.emit(Instruction::Iterate(0));

        let first = self.slot();

        self.emit(Instruction::Store(first));
        self.emit(Instruction::Store(rest));
        self.destructure(pattern, first);
        self.effect(*body);
        self.emit(Instruction::Loop(start));
        self.patch(end);

        self.next = next;
      }
      ExpressionKind::If {
        otherwise,
        test,
        then,
      } => {
        let failures = self.branch(*test);

        self.effect(*then);

        let end = self.emit(Instruction::Jump(0));

        self.patch_all(failures);
        self.effect(*otherwise);
        self.patch(end);
      }
      ExpressionKind::While { body, test } => {
        let start = self.code.len();

        let failures = self.branch(*test);
        self.effect(*body);
        self.emit(Instruction::Loop(start));
        self.patch_all(failures);
      }
      kind => {
        self.expression_kind(kind, false);
        self.emit(Instruction::Pop);
      }
    }
  }

  fn emit(&mut self, instruction: Instruction) -> usize {
    self.code.push(instruction);
    self.spans.push(self.span);
    self.code.len() - 1
  }

  fn entries(&mut self, entries: Vec<(Option<Literal>, Expression)>) -> usize {
    let entries = entries
      .into_iter()
      .map(|(key, value)| {
        self.expression(value, false);

        match key {
          Some(key) => MapEntry::Key(self.environment.constant(&key)),
          None => MapEntry::Spread,
        }
      })
      .collect();

    self.entries.push(entries);

    self.entries.len() - 1
  }

  fn expression(&mut self, expression: Expression, tail: bool) {
    let Expression { kind, span } = expression;

    let outer = mem::replace(&mut self.span, span);

    self.expression_kind(kind, tail);

    self.span = outer;
  }

  fn expression_kind(&mut self, kind: ExpressionKind, tail: bool) {
    match kind {
      ExpressionKind::Access { name, object } => {
        self.expression(*object, false);
        self.emit(Instruction::Access(name));
      }
      ExpressionKind::And(expressions) => {
        self.logical(expressions, true, tail);
      }
      ExpressionKind::Assign { .. }
      | ExpressionKind::Bind { .. }
      | ExpressionKind::For { .. }
      | ExpressionKind::While { .. } => {
        self.effect_kind(kind);
        self.constant(&Literal::Nil);
      }
      ExpressionKind::AssignField {
        name,
        object,
        value,
      } => {
        self.expression(*value, false);
        self.expression(*object, false);
        self.emit(Instruction::AssignField(name));
        self.constant(&Literal::Nil);
      }
      ExpressionKind::AssignGlobal { index, value } => {
        self.expression(*value, false);
        self.emit(Instruction::AssignGlobal(index));
        self.constant(&Literal::Nil);
      }
      ExpressionKind::Binary {
        left,
        operator,
        right,
      } => {
        self.binary(*left, operator, *right, Target::Stack);
      }
      ExpressionKind::Block {
        expressions,
        variables,
      } => {
        let next = self.next;

        self.declare(&variables);

        for variable in variables.iter().filter(|variable| variable.is_boxed())
        {
          self.emit(Instruction::Undefine(variable.slot.get()));
          self.emit(Instruction::Cell(variable.slot.get()));
        }

        self.sequence(expressions, tail);

        self.next = next;
      }
      ExpressionKind::Call {
        arguments,
        function,
      } => {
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

        self.expression(*function, false);

        let count = arguments.len();

        let shape = self.arguments(arguments, None);

        let simple = self.calls[shape].is_simple();

        if simple {
          self.calls.pop();
        }

        self.emit(match (simple, tail) {
          (false, false) => Instruction::CallWith(shape),
          (false, true) => Instruction::TailCallWith(shape),
          (true, false) => Instruction::Call(count),
          (true, true) => Instruction::TailCall(count),
        });
      }
      ExpressionKind::Constant(literal) => self.constant(&literal),
      ExpressionKind::Define { index, once, value } => {
        let defined = once.then(|| {
          self.emit(Instruction::Defined(index));
          let undefined = self.jump_if_false(Operand::Stack);
          let end = self.emit(Instruction::Jump(0));
          self.patch(undefined);
          end
        });

        self.expression(*value, false);
        self.emit(Instruction::Define(index));

        if let Some(end) = defined {
          self.patch(end);
        }

        self.constant(&Literal::Nil);
      }
      ExpressionKind::Global(index) => {
        self.emit(Instruction::Global(index));
      }
      ExpressionKind::If {
        otherwise,
        test,
        then,
      } => {
        let failures = self.branch(*test);

        let end = self.finish(*then, tail);

        self.patch_all(failures);
        let other = self.finish(*otherwise, tail);

        self.patch_all(end.into_iter().chain(other).collect());
      }
      ExpressionKind::Instance { fields, structure } => {
        for field in fields {
          self.expression(field, false);
        }

        self.emit(Instruction::Instance(structure));
      }
      ExpressionKind::Interpolate(segments) => {
        let count = segments.len();

        for segment in segments {
          self.expression(segment, false);
        }

        self.emit(Instruction::Interpolate(count));
      }
      ExpressionKind::Intrinsic {
        arguments,
        intrinsic,
      } => {
        self.intrinsic(arguments, intrinsic, Target::Stack);
      }
      ExpressionKind::Invoke {
        arguments,
        name,
        object,
      } => {
        self.expression(*object, false);

        let shape = self.arguments(arguments, Some(name));

        self.emit(if tail {
          Instruction::TailInvoke(shape)
        } else {
          Instruction::Invoke(shape)
        });
      }
      ExpressionKind::Lambda(lambda) => {
        let captures = self.closure_captures(&lambda.captures);

        let prototype = Self::prototype(
          self.environment,
          lambda,
          captures,
          &self.script,
          true,
        );

        self.emit(Instruction::Closure(prototype));
      }
      ExpressionKind::Let { bindings, body } => {
        let next = self.next;

        for (pattern, value) in bindings {
          if let Pattern::Variable(variable) = &pattern
            && !variable.is_boxed()
          {
            let slot = self.next;

            self.assign(value, slot);
            self.declare(slice::from_ref(variable));

            continue;
          }

          self.expression(value, false);
          self.declare(&pattern.variables());
          self.bind(pattern);
        }

        self.expression(*body, tail);

        self.next = next;
      }
      ExpressionKind::List(items) => {
        let count = items.len();

        let shape = self.arguments(items, None);

        if self.calls[shape].is_simple() {
          self.calls.pop();
          self.emit(Instruction::List(count));
        } else {
          self.emit(Instruction::ListWith(shape));
        }
      }
      ExpressionKind::Loop(named) => {
        if named.is_inline() {
          self.inline(named, tail);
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

        self.expression_kind(block, tail);
      }
      ExpressionKind::Map(entries) => {
        let entries = self.entries(entries);

        self.emit(Instruction::Map(entries));
      }
      ExpressionKind::Match { arms, value } => {
        let next = self.next;

        self.expression(*value, false);

        let slot = self.slot();

        self.emit(Instruction::Store(slot));

        let ends = self.arms(arms, slot, tail);

        self.emit(Instruction::NoMatch(slot));

        self.patch_all(ends);

        self.next = next;
      }
      ExpressionKind::Or(expressions) => {
        self.logical(expressions, false, tail);
      }
      ExpressionKind::Structure {
        constructor,
        structure,
      } => {
        let prototype = Self::prototype(
          self.environment,
          constructor,
          Vec::new(),
          &self.script,
          true,
        );

        self.environment.set_constructor(structure, prototype);

        self.constant(&Literal::Nil);
      }
      ExpressionKind::Test { structure, value } => {
        self.expression(*value, false);
        self.emit(Instruction::Test(structure));
      }
      ExpressionKind::Try {
        body,
        catch,
        finally,
      } => match finally {
        Some(finally) => self.finally(*body, catch, *finally),
        None => self.catch(*body, catch),
      },
      ExpressionKind::Variable(variable) => self.load(&variable),
      ExpressionKind::With { entries, object } => {
        self.expression(*object, false);

        let entries = self.entries(entries);

        self.emit(Instruction::With(entries));
      }
    }
  }

  fn finally(
    &mut self,
    body: Expression,
    arms: Vec<(Pattern, Expression)>,
    finally: Expression,
  ) {
    let next = self.next;

    let failed = self.slot();

    let result = self.slot();

    let handler = self.emit(Instruction::Handler(0));

    self.catch(body, arms);

    self.emit(Instruction::EndHandler);
    self.emit(Instruction::Store(result));
    self.constant(&Literal::Boolean(false));

    let start = self.emit(Instruction::Jump(0));

    self.patch(handler);
    self.emit(Instruction::Store(result));
    self.constant(&Literal::Boolean(true));
    self.patch(start);
    self.emit(Instruction::Store(failed));
    self.expression(finally, false);
    self.emit(Instruction::Pop);
    self.emit(Instruction::Load(result));
    self.emit(Instruction::Load(failed));

    let end = self.jump_if_false(Operand::Stack);

    self.emit(Instruction::Raise);
    self.patch(end);

    self.next = next;
  }

  fn finish(&mut self, expression: Expression, tail: bool) -> Option<usize> {
    if !tail {
      self.expression(expression, false);

      return Some(self.emit(Instruction::Jump(0)));
    }

    let next = self.next;

    let simple = match &expression.kind {
      ExpressionKind::Binary { .. }
      | ExpressionKind::Constant(_)
      | ExpressionKind::Intrinsic { .. } => true,
      ExpressionKind::Variable(variable) => self.is_local(variable),
      _ => false,
    };

    let operand = if simple {
      self.operand(expression)
    } else {
      self.expression(expression, true);
      Operand::Stack
    };

    self.next = next;

    self.emit(Instruction::Return(operand));

    None
  }

  pub(crate) fn generate(
    environment: &'a mut E,
    lambda: Lambda,
    script: &Rc<Script>,
  ) -> usize {
    Self::prototype(environment, lambda, Vec::new(), script, false)
  }

  fn inline(&mut self, named: NamedLoop, tail: bool) {
    let NamedLoop {
      arguments,
      lambda,
      variable,
      ..
    } = named;

    let next = self.next;

    let slots = arguments
      .into_iter()
      .map(|argument| {
        let slot = self.next;

        self.assign(argument, slot);
        self.slot()
      })
      .collect::<Vec<usize>>();

    self.loops.push((variable, self.code.len(), slots.clone()));

    for (pattern, slot) in lambda.positional.into_iter().zip(slots) {
      self.parameter(pattern, slot);
    }

    self.expression(*lambda.body, tail);

    self.loops.pop();

    self.next = next;
  }

  fn intrinsic(
    &mut self,
    arguments: Vec<Expression>,
    intrinsic: Intrinsic,
    to: Target,
  ) {
    let next = self.next;

    let mut arguments = arguments.into_iter();

    let left = arguments.next().unwrap();

    let (left, right) = if let Some(right) = arguments.next() {
      self.operands(left, right)
    } else {
      let operand = self.operand(left);
      (operand, operand)
    };

    self.next = next;

    self.emit(Instruction::Intrinsic {
      intrinsic,
      left,
      right,
      to,
    });
  }

  fn is_local(&self, variable: &Rc<Variable>) -> bool {
    !variable.is_boxed() && self.captured(variable).is_none()
  }

  fn jump_if_false(&mut self, operand: Operand) -> usize {
    self.emit(Instruction::JumpIfFalse { operand, target: 0 })
  }

  fn load(&mut self, variable: &Rc<Variable>) {
    let instruction = match self.captured(variable) {
      Some(capture) => Instruction::Capture(capture),
      None => Instruction::Load(variable.slot.get()),
    };

    self.emit(instruction);

    if variable.is_boxed() {
      self.emit(Instruction::Unbox(variable.name));
    }
  }

  fn local(&mut self, slot: usize) -> Operand {
    if let Ok(slot) = u16::try_from(slot) {
      Operand::Local(slot)
    } else {
      self.emit(Instruction::Load(slot));
      Operand::Stack
    }
  }

  fn logical(&mut self, expressions: Vec<Expression>, and: bool, tail: bool) {
    let mut ends = Vec::new();

    let count = expressions.len();

    if count == 0 {
      self.constant(&Literal::Boolean(and));
    }

    for (i, expression) in expressions.into_iter().enumerate() {
      let last = i + 1 == count;

      self.expression(expression, tail && last);

      if last {
        break;
      }

      self.emit(Instruction::Duplicate);

      let test = self.jump_if_false(Operand::Stack);

      if and {
        ends.push(test);
      } else {
        ends.push(self.emit(Instruction::Jump(0)));
        self.patch(test);
      }

      self.emit(Instruction::Pop);
    }

    self.patch_all(ends);
  }

  fn narrow(value: usize) -> u32 {
    u32::try_from(value).unwrap()
  }

  fn operand(&mut self, expression: Expression) -> Operand {
    match expression.kind {
      ExpressionKind::Constant(literal) => {
        let constant = self.environment.constant(&literal);

        self.operand_constant(constant)
      }
      ExpressionKind::Variable(variable) if self.is_local(&variable) => {
        self.local(variable.slot.get())
      }
      ExpressionKind::Binary { .. } | ExpressionKind::Intrinsic { .. }
        if u16::try_from(self.next).is_ok() =>
      {
        let slot = self.next;

        self.assign(expression, slot);

        self.slot();

        self.local(slot)
      }
      _ => {
        self.expression(expression, false);
        Operand::Stack
      }
    }
  }

  fn operand_constant(&mut self, constant: usize) -> Operand {
    if let Ok(constant) = u16::try_from(constant) {
      Operand::Constant(constant)
    } else {
      self.emit(Instruction::Constant(constant));
      Operand::Stack
    }
  }

  fn operands(
    &mut self,
    left: Expression,
    right: Expression,
  ) -> (Operand, Operand) {
    let simple = match &right.kind {
      ExpressionKind::Constant(_) => true,
      ExpressionKind::Variable(variable) => self.is_local(variable),
      _ => false,
    } && self.next < Self::MAX_OPERAND;

    let direct = match &left.kind {
      ExpressionKind::Variable(variable) => !variable.assigned.get(),
      _ => true,
    } && self.next < Self::MAX_OPERAND;

    let left = if simple || direct {
      self.operand(left)
    } else {
      self.expression(left, false);
      Operand::Stack
    };

    (left, self.operand(right))
  }

  fn parameter(&mut self, pattern: Pattern, slot: usize) {
    if let Pattern::Variable(variable) = pattern {
      variable.slot.set(slot);

      if variable.is_boxed() {
        self.emit(Instruction::Cell(slot));
      }

      return;
    }

    self.declare(&pattern.variables());

    self.destructure(pattern, slot);
  }

  fn patch(&mut self, index: usize) {
    let end = self.code.len();

    match &mut self.code[index] {
      Instruction::Find(target)
      | Instruction::Handler(target)
      | Instruction::Iterate(target)
      | Instruction::Jump(target) => *target = end,
      Instruction::JumpIfFalse { target, .. }
      | Instruction::JumpUnless { target, .. }
      | Instruction::Split { target, .. } => *target = Self::narrow(end),
      instruction => unreachable!("{instruction:?} does not jump"),
    }
  }

  fn patch_all(&mut self, indices: Vec<usize>) {
    for index in indices {
      self.patch(index);
    }
  }

  fn pattern(
    &mut self,
    pattern: Pattern,
    slot: usize,
    failures: &mut Vec<usize>,
  ) {
    match pattern {
      Pattern::Any => {}
      Pattern::Constant(literal) => {
        let left = self.local(slot);

        let constant = self.environment.constant(&literal);

        let right = self.operand_constant(constant);

        failures.push(self.emit(Instruction::JumpUnless {
          left,
          operator: Operator::Equal,
          right,
          target: 0,
        }));
      }
      Pattern::Guard { pattern, test } => {
        self.pattern(*pattern, slot, failures);
        failures.extend(self.branch(*test));
      }
      Pattern::Instance { fields, structure } => {
        self.emit(Instruction::Load(slot));
        self.emit(Instruction::Test(structure));
        failures.push(self.jump_if_false(Operand::Stack));

        for (index, pattern) in fields {
          self.emit(Instruction::Load(slot));
          self.emit(Instruction::Field(index));
          self.subpattern(pattern, failures);
        }
      }
      Pattern::List { items, rest } => {
        let list = if items.is_empty() {
          if rest.is_some() {
            self.emit(Instruction::Load(slot));
            self.emit(Instruction::IsList);
            failures.push(self.jump_if_false(Operand::Stack));
          }

          slot
        } else {
          let list = self.slot();

          self.emit(Instruction::Load(slot));
          self.emit(Instruction::Store(list));

          list
        };

        for item in items {
          let first = match &item {
            Pattern::Variable(variable) if !variable.is_boxed() => {
              variable.slot.get()
            }
            _ => self.slot(),
          };

          failures.push(self.emit(Instruction::Split {
            first: Self::narrow(first),
            list: Self::narrow(list),
            target: 0,
          }));

          if !matches!(&item, Pattern::Variable(variable) if !variable.is_boxed())
          {
            self.pattern(item, first, failures);
          }
        }

        let rest = rest.map_or_else(
          || Pattern::Constant(Literal::List(Vec::new())),
          |rest| *rest,
        );

        self.pattern(rest, list, failures);
      }
      Pattern::Map { entries, rest } => {
        self.emit(Instruction::Load(slot));
        self.emit(Instruction::IsMap);
        failures.push(self.jump_if_false(Operand::Stack));

        let mut keys = Vec::new();

        for (key, pattern) in entries {
          keys.push(MapEntry::Key(self.environment.constant(&key)));

          self.emit(Instruction::Load(slot));
          self.constant(&key);
          failures.push(self.emit(Instruction::Find(0)));
          self.subpattern(pattern, failures);
        }

        if let Some(rest) = rest {
          self.entries.push(keys);
          self.emit(Instruction::Load(slot));
          self.emit(Instruction::Without(self.entries.len() - 1));
          self.subpattern(*rest, failures);
        }
      }
      Pattern::Or(patterns) => {
        let count = patterns.len();

        let mut ends = Vec::new();

        for (i, pattern) in patterns.into_iter().enumerate() {
          if i + 1 == count {
            self.pattern(pattern, slot, failures);
          } else {
            let mut failures = Vec::new();

            self.pattern(pattern, slot, &mut failures);

            ends.push(self.emit(Instruction::Jump(0)));

            self.patch_all(failures);
          }
        }

        self.patch_all(ends);
      }
      Pattern::Variable(variable) => {
        self.emit(Instruction::Load(slot));
        self.store(&variable);
      }
    }
  }

  fn prototype(
    environment: &mut E,
    lambda: Lambda,
    captures: Vec<Capture>,
    script: &Rc<Script>,
    tail: bool,
  ) -> usize {
    let Lambda {
      body,
      captures: variables,
      labels,
      name,
      names,
      positional,
      rest,
    } = lambda;

    let parameters =
      positional.len() + usize::from(rest.is_some()) + labels.len();

    let mut generator = Generator {
      calls: Vec::new(),
      captures: variables,
      code: Vec::new(),
      entries: Vec::new(),
      environment,
      locals: parameters,
      loops: Vec::new(),
      next: parameters,
      script: script.clone(),
      span: body.span,
      spans: Vec::new(),
    };

    let mut prototype = Prototype {
      calls: Vec::new(),
      captures,
      code: Vec::new(),
      entries: Vec::new(),
      labels: labels
        .iter()
        .map(|label| (label.name, label.default.is_none()))
        .collect(),
      locals: 0,
      name,
      names,
      positional: positional.len(),
      rest: rest.is_some(),
      script: script.clone(),
      spans: Vec::new(),
    };

    let mut slots = 0..;

    for pattern in positional.into_iter().chain(rest) {
      generator.parameter(pattern, slots.next().unwrap());
    }

    for label in labels {
      let slot = slots.next().unwrap();

      if let Some(default) = label.default {
        generator.emit(Instruction::Supplied(slot));
        let missing = generator.jump_if_false(Operand::Stack);
        let end = generator.emit(Instruction::Jump(0));
        generator.patch(missing);
        generator.expression(default, false);
        generator.emit(Instruction::Store(slot));
        generator.patch(end);
      }

      generator.parameter(Pattern::Variable(label.variable), slot);
    }

    if tail {
      generator.finish(*body, true);
    } else {
      generator.expression(*body, false);
      generator.emit(Instruction::Return(Operand::Stack));
    }

    let Generator {
      calls,
      code,
      entries,
      environment,
      locals,
      spans,
      ..
    } = generator;

    prototype.calls = calls;
    prototype.code = code;
    prototype.entries = entries;
    prototype.locals = locals;
    prototype.spans = spans;

    environment.prototype(prototype)
  }

  fn sequence(&mut self, expressions: Vec<Expression>, tail: bool) {
    let count = expressions.len();

    if count == 0 {
      self.constant(&Literal::Nil);
    }

    for (i, expression) in expressions.into_iter().enumerate() {
      let last = i + 1 == count;

      if last {
        self.expression(expression, tail);
      } else {
        self.effect(expression);
      }
    }
  }

  fn slot(&mut self) -> usize {
    self.next += 1;
    self.locals = self.locals.max(self.next);
    self.next - 1
  }

  fn store(&mut self, variable: &Variable) {
    let slot = variable.slot.get();

    if variable.is_boxed() && variable.hoisted {
      self.emit(Instruction::StoreCell(slot));
      return;
    }

    self.emit(Instruction::Store(slot));

    if variable.is_boxed() {
      self.emit(Instruction::Cell(slot));
    }
  }

  fn subpattern(&mut self, pattern: Pattern, failures: &mut Vec<usize>) {
    let slot = self.slot();

    self.emit(Instruction::Store(slot));

    self.pattern(pattern, slot, failures);
  }
}
