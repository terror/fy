use super::*;

pub(crate) struct Generator<'a, E> {
  calls: Vec<CallShape>,
  captures: Vec<Rc<Variable>>,
  code: Vec<Instruction>,
  entries: Vec<Vec<MapEntry>>,
  environment: &'a mut E,
  locals: usize,
  next: usize,
  script: Rc<Script>,
  span: Span,
  spans: Vec<Span>,
}

impl<'a, E: Environment> Generator<'a, E> {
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
      .map(|(pattern, result)| {
        let next = self.next;

        self.declare(&pattern.variables());

        let mut failures = Vec::new();

        self.pattern(pattern, slot, &mut failures);

        self.expression(result, tail);

        let end = self.emit(Instruction::Jump(0));

        self.patch_all(failures);

        self.next = next;

        end
      })
      .collect()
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
      ExpressionKind::Assign { value, variable } => {
        self.expression(*value, false);

        let boxed = variable.is_boxed();

        let instruction = match self.captured(&variable) {
          Some(capture) => Instruction::StoreCapture(capture),
          None if boxed => Instruction::StoreCell(variable.slot.get()),
          None => Instruction::Store(variable.slot.get()),
        };

        self.emit(instruction);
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
        self.expression(*left, false);
        self.expression(*right, false);
        self.emit(Instruction::Binary(operator));
      }
      ExpressionKind::Bind { pattern, value } => {
        self.expression(*value, false);
        self.bind(pattern);
        self.constant(&Literal::Nil);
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
          let undefined = self.emit(Instruction::JumpIfFalse(0));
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
        self.expression(*body, false);
        self.emit(Instruction::Pop);
        self.emit(Instruction::Loop(start));
        self.patch(end);
        self.constant(&Literal::Nil);

        self.next = next;
      }
      ExpressionKind::Global(index) => {
        self.emit(Instruction::Global(index));
      }
      ExpressionKind::If {
        otherwise,
        test,
        then,
      } => {
        self.expression(*test, false);
        let test = self.emit(Instruction::JumpIfFalse(0));
        self.expression(*then, tail);
        let end = self.emit(Instruction::Jump(0));
        self.patch(test);
        self.expression(*otherwise, tail);
        self.patch(end);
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
      ExpressionKind::While { body, test } => {
        let start = self.code.len();

        self.expression(*test, false);
        let end = self.emit(Instruction::JumpIfFalse(0));
        self.expression(*body, false);
        self.emit(Instruction::Pop);
        self.emit(Instruction::Loop(start));
        self.patch(end);
        self.constant(&Literal::Nil);
      }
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

    let end = self.emit(Instruction::JumpIfFalse(0));

    self.emit(Instruction::Raise);
    self.patch(end);

    self.next = next;
  }

  pub(crate) fn generate(
    environment: &'a mut E,
    lambda: Lambda,
    script: &Rc<Script>,
  ) -> usize {
    Self::prototype(environment, lambda, Vec::new(), script, false)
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

      let test = self.emit(Instruction::JumpIfFalse(0));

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
      | Instruction::Jump(target)
      | Instruction::JumpIfFalse(target)
      | Instruction::Split(target) => *target = end,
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
        self.emit(Instruction::Load(slot));
        self.constant(&literal);
        self.emit(Instruction::Binary(Operator::Equal));
        failures.push(self.emit(Instruction::JumpIfFalse(0)));
      }
      Pattern::Guard { pattern, test } => {
        self.pattern(*pattern, slot, failures);
        self.expression(*test, false);
        failures.push(self.emit(Instruction::JumpIfFalse(0)));
      }
      Pattern::Instance { fields, structure } => {
        self.emit(Instruction::Load(slot));
        self.emit(Instruction::Test(structure));
        failures.push(self.emit(Instruction::JumpIfFalse(0)));

        for (index, pattern) in fields {
          self.emit(Instruction::Load(slot));
          self.emit(Instruction::Field(index));
          self.subpattern(pattern, failures);
        }
      }
      Pattern::List { items, rest } => {
        let list = self.slot();

        self.emit(Instruction::Load(slot));
        self.emit(Instruction::Store(list));

        for item in items {
          self.emit(Instruction::Load(list));
          failures.push(self.emit(Instruction::Split(0)));

          let first = self.slot();

          self.emit(Instruction::Store(first));
          self.emit(Instruction::Store(list));
          self.pattern(item, first, failures);
        }

        if let Some(rest) = rest {
          self.emit(Instruction::Load(list));
          self.emit(Instruction::IsList);
          failures.push(self.emit(Instruction::JumpIfFalse(0)));
          self.pattern(*rest, list, failures);
        } else {
          let empty = Pattern::Constant(Literal::List(Vec::new()));

          self.pattern(empty, list, failures);
        }
      }
      Pattern::Map { entries, rest } => {
        self.emit(Instruction::Load(slot));
        self.emit(Instruction::IsMap);
        failures.push(self.emit(Instruction::JumpIfFalse(0)));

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
        let missing = generator.emit(Instruction::JumpIfFalse(0));
        let end = generator.emit(Instruction::Jump(0));
        generator.patch(missing);
        generator.expression(default, false);
        generator.emit(Instruction::Store(slot));
        generator.patch(end);
      }

      generator.parameter(Pattern::Variable(label.variable), slot);
    }

    generator.expression(*body, tail);
    generator.emit(Instruction::Return);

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

      self.expression(expression, tail && last);

      if !last {
        self.emit(Instruction::Pop);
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
