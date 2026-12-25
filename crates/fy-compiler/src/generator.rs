use super::*;

mod bindings;
mod calls;
mod control;
mod operands;
mod patterns;

pub(crate) struct Generator<'a, E> {
  calls: Table<CallId, CallShape>,
  captures: Table<CaptureId, Rc<Variable>>,
  code: Table<Address, Instruction>,
  entries: Table<EntriesId, Vec<MapEntry>>,
  environment: &'a mut E,
  live: Vec<(Rc<Variable>, Address)>,
  locals: usize,
  loops: Vec<(Rc<Variable>, Address, Vec<Slot>)>,
  next: Slot,
  script: Rc<Script>,
  span: Span,
  spans: Table<Address, Span>,
  variables: Vec<Local>,
}

impl<'a, E: Environment> Generator<'a, E> {
  const MAX_OPERAND: usize = 1 << 15;

  fn captured(&self, variable: &Rc<Variable>) -> Option<CaptureId> {
    self
      .captures
      .position(|capture| Rc::ptr_eq(capture, variable))
  }

  fn constant(&mut self, literal: &Literal) {
    let constant = self.environment.constant(literal);

    self.emit(Instruction::Constant(constant));
  }

  fn define(&mut self, index: GlobalId, once: bool, value: Expression) {
    let defined = once.then(|| {
      self.emit(Instruction::Defined(index));
      let undefined = self.jump_if_false(Operand::Stack);
      let end = self.jump(Instruction::Jump(Address::UNPATCHED));
      self.patch(undefined);
      end
    });

    self.expression(value, Position::Value);
    self.emit(Instruction::Define(index));

    if let Some(end) = defined {
      self.patch(end);
    }

    self.constant(&Literal::Nil);
  }

  fn effect(&mut self, expression: Expression) {
    let Expression { kind, span } = expression;

    self.spanned(span, |this| {
      this.effect_kind(kind);
    });
  }

  fn effect_kind(&mut self, kind: ExpressionKind) {
    match kind {
      ExpressionKind::Assign { value, variable } => {
        if self.is_local(&variable) {
          self.assign(*value, variable.slot());
          return;
        }

        self.expression(*value, Position::Value);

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
          self.live(variable);
          return;
        }

        self.expression(*value, Position::Value);
        self.bind(pattern);
      }
      ExpressionKind::Constant(_) => {}
      ExpressionKind::Fold {
        arguments,
        operator,
      } => {
        self.fold(arguments, operator, Target::Stack);
      }
      ExpressionKind::For {
        body,
        list,
        pattern,
      } => {
        self.for_loop(pattern, *list, *body);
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
        self.expression_kind(kind, Position::Value);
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
        self.expression(value, Position::Value);

        match key {
          Some(key) => MapEntry::Key(self.environment.constant(&key)),
          None => MapEntry::Spread,
        }
      })
      .collect();

    self.entries.push(entries)
  }

  fn expression(&mut self, expression: Expression, position: Position) {
    let Expression { kind, span } = expression;

    self.spanned(span, |this| this.expression_kind(kind, position));
  }

  fn expression_kind(&mut self, kind: ExpressionKind, position: Position) {
    match kind {
      ExpressionKind::Access { name, object } => {
        self.expression(*object, Position::Value);
        self.emit(Instruction::Access(name));
      }
      ExpressionKind::And(expressions) => {
        self.logical(expressions, Connective::And, position);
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
        self.expression(*value, Position::Value);
        self.expression(*object, Position::Value);
        self.emit(Instruction::AssignField(name));
        self.constant(&Literal::Nil);
      }
      ExpressionKind::AssignGlobal { index, value } => {
        self.expression(*value, Position::Value);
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
        self.block(expressions, &variables, position);
      }
      ExpressionKind::Call {
        arguments,
        function,
      } => {
        self.call(arguments, *function, position);
      }
      ExpressionKind::Constant(literal) => self.constant(&literal),
      ExpressionKind::Define { index, once, value } => {
        self.define(index, once, *value);
      }
      ExpressionKind::Fold {
        arguments,
        operator,
      } => {
        self.fold(arguments, operator, Target::Stack);
      }
      ExpressionKind::Global(index) => {
        self.emit(Instruction::Global(index));
      }
      ExpressionKind::If {
        otherwise,
        test,
        then,
      } => {
        self.conditional(*test, *then, *otherwise, position);
      }
      ExpressionKind::Instance { fields, structure } => {
        for field in fields {
          self.expression(field, Position::Value);
        }

        self.emit(Instruction::Instance(structure));
      }
      ExpressionKind::Interpolate(segments) => {
        let count = segments.len();

        for segment in segments {
          self.expression(segment, Position::Value);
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
        self.invoke(arguments, name, *object, position);
      }
      ExpressionKind::Lambda(lambda) => {
        self.closure(lambda);
      }
      ExpressionKind::Let { bindings, body } => {
        self.let_form(bindings, *body, position);
      }
      ExpressionKind::List(items) => {
        self.list(items);
      }
      ExpressionKind::Loop(named) => {
        self.named(named, position);
      }
      ExpressionKind::Map(entries) => {
        let entries = self.entries(entries);

        self.emit(Instruction::Map(entries));
      }
      ExpressionKind::Match { arms, value } => {
        self.match_form(arms, *value, position);
      }
      ExpressionKind::Or(expressions) => {
        self.logical(expressions, Connective::Or, position);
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
          Position::Tail,
        );

        self.environment.set_constructor(structure, prototype);

        self.constant(&Literal::Nil);
      }
      ExpressionKind::Test { structure, value } => {
        self.expression(*value, Position::Value);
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
        self.expression(*object, Position::Value);

        let entries = self.entries(entries);

        self.emit(Instruction::With(entries));
      }
    }
  }

  fn finish(
    &mut self,
    expression: Expression,
    position: Position,
  ) -> Option<Jump> {
    if position == Position::Value {
      self.expression(expression, Position::Value);

      return Some(self.jump(Instruction::Jump(Address::UNPATCHED)));
    }

    let operand = self.temporary(|this| {
      let simple = match &expression.kind {
        ExpressionKind::Binary { .. }
        | ExpressionKind::Constant(_)
        | ExpressionKind::Fold { .. }
        | ExpressionKind::Intrinsic { .. } => true,
        ExpressionKind::Variable(variable) => this.is_local(variable),
        _ => false,
      };

      if simple {
        this.operand(expression)
      } else {
        this.expression(expression, Position::Tail);
        Operand::Stack
      }
    });

    self.emit(Instruction::Return(operand));

    None
  }

  pub(crate) fn generate(
    environment: &'a mut E,
    lambda: Lambda,
    script: &Rc<Script>,
  ) -> PrototypeId {
    Self::prototype(
      environment,
      lambda,
      Table::default(),
      script,
      Position::Value,
    )
  }

  fn prototype(
    environment: &mut E,
    lambda: Lambda,
    captures: Table<CaptureId, Capture>,
    script: &Rc<Script>,
    position: Position,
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

    let free = variables.iter().map(|variable| variable.name).collect();

    let mut generator = Generator {
      calls: Table::default(),
      captures: variables.into(),
      code: Table::default(),
      entries: Table::default(),
      environment,
      live: Vec::new(),
      locals: parameters,
      loops: Vec::new(),
      next: Slot::new(parameters),
      script: script.clone(),
      span: body.span,
      spans: Table::default(),
      variables: Vec::new(),
    };

    let mut prototype = Prototype {
      calls: Table::default(),
      captures,
      code: Table::default(),
      entries: Table::default(),
      free,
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
      toplevel: position == Position::Value,
      variables: Vec::new(),
    };

    let mut slots = (0..).map(Slot::new);

    for pattern in positional.into_iter().chain(rest) {
      generator.parameter(pattern, slots.next().unwrap());
    }

    for label in labels {
      let slot = slots.next().unwrap();

      generator.label(label, slot);
    }

    if position == Position::Tail {
      generator.finish(*body, Position::Tail);
    } else {
      generator.expression(*body, Position::Value);
      generator.emit(Instruction::Return(Operand::Stack));
    }

    generator.release(Slot::FIRST);

    let Generator {
      calls,
      code,
      entries,
      environment,
      locals,
      spans,
      variables,
      ..
    } = generator;

    prototype.calls = calls;
    prototype.code = code;
    prototype.entries = entries;
    prototype.locals = locals;
    prototype.spans = spans;
    prototype.variables = variables;

    debug_assert_eq!(Verifier::verify(&*environment, &prototype), Ok(()));

    environment.prototype(prototype)
  }

  fn push(&mut self, instruction: Instruction) -> Address {
    self.spans.push(self.span);
    self.code.push(instruction)
  }

  fn sequence(&mut self, expressions: Vec<Expression>, position: Position) {
    let count = expressions.len();

    if count == 0 {
      self.constant(&Literal::Nil);
    }

    for (i, expression) in expressions.into_iter().enumerate() {
      let last = i + 1 == count;

      if last {
        self.expression(expression, position);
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

  fn spanned<T>(&mut self, span: Span, f: impl FnOnce(&mut Self) -> T) -> T {
    let outer = mem::replace(&mut self.span, span);

    let value = grow(|| f(self));

    self.span = outer;

    value
  }

  fn temporary<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
    let next = self.next;

    let value = f(self);

    self.release(next);

    self.next = next;

    value
  }
}
