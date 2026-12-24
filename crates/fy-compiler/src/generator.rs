use super::*;

pub(crate) struct Generator<'a, E> {
  calls: Table<CallId, CallShape>,
  captures: Table<CaptureId, Rc<Variable>>,
  code: Table<Address, Instruction>,
  entries: Table<EntriesId, Vec<MapEntry>>,
  environment: &'a mut E,
  locals: usize,
  loops: Vec<(Rc<Variable>, Address, Vec<Slot>)>,
  next: Slot,
  script: Rc<Script>,
  span: Span,
  spans: Table<Address, Span>,
}

impl<'a, E: Environment> Generator<'a, E> {
  const MAX_OPERAND: usize = 1 << 15;

  fn arguments(
    &mut self,
    arguments: Vec<(Argument, Expression)>,
    name: Option<NameId>,
  ) -> CallId {
    let (shape, arguments): (Vec<Argument>, Vec<Expression>) =
      arguments.into_iter().unzip();

    for argument in arguments {
      self.expression(argument, false);
    }

    self.calls.push(CallShape {
      arguments: shape,
      name,
    })
  }

  fn arms(
    &mut self,
    arms: Vec<(Pattern, Expression)>,
    slot: Slot,
    tail: bool,
  ) -> Vec<Jump> {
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

  fn assign(&mut self, expression: Expression, slot: Slot) {
    let next = self.next;

    self.locals = self.locals.max(slot.next().index());

    let Some(to) = Short::new(slot) else {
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

  fn assign_all(&mut self, arguments: Vec<Expression>, slots: &[Slot]) {
    let next = self.next;

    let mut moves = Vec::new();

    let last = slots.last().copied();

    for (argument, slot) in arguments.into_iter().zip(slots) {
      if let ExpressionKind::Variable(variable) = &argument.kind
        && !variable.assigned.get()
        && self.is_local(variable)
        && variable.slot() == *slot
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
      if let Some(to) = Short::new(slot) {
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

  fn branch(&mut self, test: Expression) -> Vec<Jump> {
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

        vec![self.jump(Instruction::JumpUnless {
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
          let failures = self.branch(expression);
          ends.push(self.jump(Instruction::Jump(Address::UNPATCHED)));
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

        let end = self.jump(Instruction::Jump(Address::UNPATCHED));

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

  fn captured(&self, variable: &Rc<Variable>) -> Option<CaptureId> {
    self
      .captures
      .position(|capture| Rc::ptr_eq(capture, variable))
  }

  fn catch(&mut self, body: Expression, arms: Vec<(Pattern, Expression)>) {
    if arms.is_empty() {
      self.expression(body, false);
      return;
    }

    let next = self.next;

    let handler = self.jump(Instruction::Handler(Address::UNPATCHED));

    self.expression(body, false);

    self.emit(Instruction::EndHandler);

    let end = self.jump(Instruction::Jump(Address::UNPATCHED));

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

  fn constant(&mut self, literal: &Literal) {
    let constant = self.environment.constant(literal);

    self.emit(Instruction::Constant(constant));
  }

  fn declare(&mut self, variables: &[Rc<Variable>]) {
    for variable in variables {
      let slot = self.slot();

      variable.slot.set(Some(slot));
    }
  }

  fn destructure(&mut self, pattern: Pattern, slot: Slot) {
    let mut failures = Vec::new();

    self.pattern(pattern, slot, &mut failures);

    if failures.is_empty() {
      return;
    }

    let end = self.jump(Instruction::Jump(Address::UNPATCHED));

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
          self.assign(*value, variable.slot());
          return;
        }

        self.expression(*value, false);

        self.emit(match self.captured(&variable) {
          Some(capture) => Instruction::StoreCapture(capture),
          None => Instruction::StoreCell(variable.slot()),
        });
      }
      ExpressionKind::Bind { pattern, value } => {
        if let Pattern::Variable(variable) = &pattern
          && !variable.is_boxed()
        {
          self.assign(*value, variable.slot());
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

        let start = self.code.next();

        self.emit(Instruction::Load(rest));

        let end = self.jump(Instruction::Iterate(Address::UNPATCHED));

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

        let end = self.jump(Instruction::Jump(Address::UNPATCHED));

        self.patch_all(failures);
        self.effect(*otherwise);
        self.patch(end);
      }
      ExpressionKind::While { body, test } => {
        let start = self.code.next();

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

  fn emit(&mut self, instruction: Instruction) {
    self.push(instruction);
  }

  fn entries(
    &mut self,
    entries: Vec<(Option<Literal>, Expression)>,
  ) -> EntriesId {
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

    self.entries.push(entries)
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
          self.emit(Instruction::Undefine(variable.slot()));
          self.emit(Instruction::Cell(variable.slot()));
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
          let end = self.jump(Instruction::Jump(Address::UNPATCHED));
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
          Table::default(),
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

    let handler = self.jump(Instruction::Handler(Address::UNPATCHED));

    self.catch(body, arms);

    self.emit(Instruction::EndHandler);
    self.emit(Instruction::Store(result));
    self.constant(&Literal::Boolean(false));

    let start = self.jump(Instruction::Jump(Address::UNPATCHED));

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

  fn finish(&mut self, expression: Expression, tail: bool) -> Option<Jump> {
    if !tail {
      self.expression(expression, false);

      return Some(self.jump(Instruction::Jump(Address::UNPATCHED)));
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
  ) -> PrototypeId {
    Self::prototype(environment, lambda, Table::default(), script, false)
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
      .collect::<Vec<Slot>>();

    self.loops.push((variable, self.code.next(), slots.clone()));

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

  fn jump(&mut self, instruction: Instruction) -> Jump {
    Jump::new(self.push(instruction))
  }

  fn jump_if_false(&mut self, operand: Operand) -> Jump {
    self.jump(Instruction::JumpIfFalse {
      operand,
      target: Address::UNPATCHED,
    })
  }

  fn load(&mut self, variable: &Rc<Variable>) {
    let instruction = match self.captured(variable) {
      Some(capture) => Instruction::Capture(capture),
      None => Instruction::Load(variable.slot()),
    };

    self.emit(instruction);

    if variable.is_boxed() {
      self.emit(Instruction::Unbox(variable.name));
    }
  }

  fn local(&mut self, slot: Slot) -> Operand {
    if let Some(slot) = Short::new(slot) {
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
        ends.push(self.jump(Instruction::Jump(Address::UNPATCHED)));
        self.patch(test);
      }

      self.emit(Instruction::Pop);
    }

    self.patch_all(ends);
  }

  fn operand(&mut self, expression: Expression) -> Operand {
    match expression.kind {
      ExpressionKind::Constant(literal) => {
        let constant = self.environment.constant(&literal);

        self.operand_constant(constant)
      }
      ExpressionKind::Variable(variable) if self.is_local(&variable) => {
        self.local(variable.slot())
      }
      ExpressionKind::Binary { .. } | ExpressionKind::Intrinsic { .. }
        if Short::new(self.next).is_some() =>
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

  fn operand_constant(&mut self, constant: ConstantId) -> Operand {
    if let Some(constant) = Short::new(constant) {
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
    } && self.next.index() < Self::MAX_OPERAND;

    let direct = match &left.kind {
      ExpressionKind::Variable(variable) => !variable.assigned.get(),
      _ => true,
    } && self.next.index() < Self::MAX_OPERAND;

    let left = if simple || direct {
      self.operand(left)
    } else {
      self.expression(left, false);
      Operand::Stack
    };

    (left, self.operand(right))
  }

  fn parameter(&mut self, pattern: Pattern, slot: Slot) {
    if let Pattern::Variable(variable) = pattern {
      variable.slot.set(Some(slot));

      if variable.is_boxed() {
        self.emit(Instruction::Cell(slot));
      }

      return;
    }

    self.declare(&pattern.variables());

    self.destructure(pattern, slot);
  }

  fn patch(&mut self, jump: Jump) {
    let end = self.code.next();

    *self.code[jump.address()].target_mut().unwrap() = end;
  }

  fn patch_all(&mut self, jumps: Vec<Jump>) {
    for jump in jumps {
      self.patch(jump);
    }
  }

  fn pattern(
    &mut self,
    pattern: Pattern,
    slot: Slot,
    failures: &mut Vec<Jump>,
  ) {
    match pattern {
      Pattern::Any => {}
      Pattern::Constant(literal) => {
        let left = self.local(slot);

        let constant = self.environment.constant(&literal);

        let right = self.operand_constant(constant);

        failures.push(self.jump(Instruction::JumpUnless {
          left,
          operator: Operator::Equal,
          right,
          target: Address::UNPATCHED,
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
              variable.slot()
            }
            _ => self.slot(),
          };

          failures.push(self.jump(Instruction::Split {
            first,
            list,
            target: Address::UNPATCHED,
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
          failures.push(self.jump(Instruction::Find(Address::UNPATCHED)));
          self.subpattern(pattern, failures);
        }

        if let Some(rest) = rest {
          let keys = self.entries.push(keys);

          self.emit(Instruction::Load(slot));
          self.emit(Instruction::Without(keys));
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

            ends.push(self.jump(Instruction::Jump(Address::UNPATCHED)));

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
    captures: Table<CaptureId, Capture>,
    script: &Rc<Script>,
    tail: bool,
  ) -> PrototypeId {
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
      calls: Table::default(),
      captures: variables.into(),
      code: Table::default(),
      entries: Table::default(),
      environment,
      locals: parameters,
      loops: Vec::new(),
      next: Slot::new(parameters),
      script: script.clone(),
      span: body.span,
      spans: Table::default(),
    };

    let mut prototype = Prototype {
      calls: Table::default(),
      captures,
      code: Table::default(),
      entries: Table::default(),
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
      spans: Table::default(),
    };

    let mut slots = (0..).map(Slot::new);

    for pattern in positional.into_iter().chain(rest) {
      generator.parameter(pattern, slots.next().unwrap());
    }

    for label in labels {
      let slot = slots.next().unwrap();

      if let Some(default) = label.default {
        generator.emit(Instruction::Supplied(slot));
        let missing = generator.jump_if_false(Operand::Stack);
        let end = generator.jump(Instruction::Jump(Address::UNPATCHED));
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

    debug_assert_eq!(Verifier::verify(&*environment, &prototype), Ok(()));

    environment.prototype(prototype)
  }

  fn push(&mut self, instruction: Instruction) -> Address {
    self.spans.push(self.span);
    self.code.push(instruction)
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

  fn slot(&mut self) -> Slot {
    let slot = self.next;

    self.next = slot.next();
    self.locals = self.locals.max(self.next.index());

    slot
  }

  fn store(&mut self, variable: &Variable) {
    let slot = variable.slot();

    if variable.is_boxed() && variable.hoisted {
      self.emit(Instruction::StoreCell(slot));
      return;
    }

    self.emit(Instruction::Store(slot));

    if variable.is_boxed() {
      self.emit(Instruction::Cell(slot));
    }
  }

  fn subpattern(&mut self, pattern: Pattern, failures: &mut Vec<Jump>) {
    let slot = self.slot();

    self.emit(Instruction::Store(slot));

    self.pattern(pattern, slot, failures);
  }
}
