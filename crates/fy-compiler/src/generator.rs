use super::*;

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

  fn arms(
    &mut self,
    arms: Vec<(Pattern, Expression)>,
    slot: Slot,
    position: Position,
  ) -> Vec<Jump> {
    arms
      .into_iter()
      .filter_map(|(pattern, result)| {
        self.temporary(|this| {
          this.declare(&pattern.variables());

          let mut failures = Vec::new();

          this.pattern(pattern, slot, &mut failures);

          let end = this.finish(result, position);

          this.patch_all(failures);

          end
        })
      })
      .collect()
  }

  fn assign(&mut self, expression: Expression, slot: Slot) {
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

  fn assign_all(&mut self, arguments: Vec<Expression>, slots: &[Slot]) {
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
        this.copy(temporary, slot);
      }
    });
  }

  fn binary(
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

  fn bind(&mut self, pattern: Pattern) {
    if let Pattern::Variable(variable) = pattern {
      self.store(&variable);
      return;
    }

    let slot = self.slot();

    self.emit(Instruction::Store(slot));

    self.destructure(pattern, slot);
  }

  fn block(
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

  fn branch(&mut self, test: Expression) -> Vec<Jump> {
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

  fn call(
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

  fn captured(&self, variable: &Rc<Variable>) -> Option<CaptureId> {
    self
      .captures
      .position(|capture| Rc::ptr_eq(capture, variable))
  }

  fn catch(&mut self, body: Expression, arms: Vec<(Pattern, Expression)>) {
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

  fn closure(&mut self, lambda: Lambda) {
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

  fn conclude(&mut self, expression: Expression, position: Position) {
    if position == Position::Value {
      self.expression(expression, Position::Value);
      return;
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
  }

  fn conditional(
    &mut self,
    test: Expression,
    then: Expression,
    otherwise: Expression,
    position: Position,
  ) {
    let failures = self.branch(test);

    let end = self.finish(then, position);

    self.patch_all(failures);
    self.conclude(otherwise, position);
    self.patch_all(end.into_iter().collect());
  }

  fn constant(&mut self, literal: &Literal) {
    let constant = self.environment.constant(literal);

    self.emit(Instruction::Constant(constant));
  }

  fn copy(&mut self, from: Slot, to: Slot) {
    if let Some(to) = Short::new(to) {
      let from = self.local(from);
      self.emit(Instruction::Move { from, to });
    } else {
      self.emit(Instruction::Load(from));
      self.emit(Instruction::Store(to));
    }
  }

  fn declare(&mut self, variables: &[Rc<Variable>]) {
    for variable in variables {
      let slot = self.slot();

      variable.slot.set(Some(slot));
    }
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

  fn finally(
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

  fn finish(
    &mut self,
    expression: Expression,
    position: Position,
  ) -> Option<Jump> {
    self.conclude(expression, position);

    (position == Position::Value)
      .then(|| self.jump(Instruction::Jump(Address::UNPATCHED)))
  }

  fn fold(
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

  fn for_loop(&mut self, pattern: Pattern, list: Expression, body: Expression) {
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

  pub(crate) fn generate(
    environment: &'a mut E,
    lambda: Lambda,
    script: &Rc<Script>,
  ) -> PrototypeId {
    let captures = (0..lambda.captures.len())
      .map(|index| Capture::Slot(Slot::new(index)))
      .collect();

    Self::prototype(environment, lambda, captures, script, Position::Value)
  }

  fn held(&mut self, expression: Expression, settled: bool) -> Operand {
    let direct = match &expression.kind {
      ExpressionKind::Variable(variable) => !variable.assigned.get(),
      _ => true,
    } && self.next.index() < Self::MAX_OPERAND;

    if settled || direct {
      self.operand(expression)
    } else {
      self.expression(expression, Position::Value);
      Operand::Stack
    }
  }

  fn inline(&mut self, named: NamedLoop, position: Position) {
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

  fn intrinsic(
    &mut self,
    arguments: Vec<Expression>,
    intrinsic: Intrinsic,
    to: Target,
  ) {
    let (left, right) = self.temporary(|this| {
      let mut arguments = arguments.into_iter();

      let left = arguments.next().unwrap();

      match (arguments.next(), arguments.next()) {
        (None, _) => {
          let operand = this.operand(left);
          (operand, operand)
        }
        (Some(right), None) => this.operands(left, right),
        (Some(right), Some(last)) => {
          let simple = this.is_simple(&last);

          let left_simple = simple && this.is_simple(&right);

          let left = this.held(left, left_simple);
          let right = this.held(right, simple);

          this.expression(last, Position::Value);

          (left, right)
        }
      }
    });

    self.emit(Instruction::Intrinsic {
      intrinsic,
      left,
      right,
      to,
    });
  }

  fn invoke(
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

  fn is_boolean(expression: &Expression) -> bool {
    match &expression.kind {
      ExpressionKind::Binary { operator, .. } => operator.is_comparison(),
      ExpressionKind::Intrinsic { intrinsic, .. } => matches!(
        intrinsic,
        Intrinsic::Empty | Intrinsic::Nil | Intrinsic::Not
      ),
      _ => false,
    }
  }

  fn is_local(&self, variable: &Rc<Variable>) -> bool {
    !variable.is_boxed() && self.captured(variable).is_none()
  }

  fn is_simple(&self, expression: &Expression) -> bool {
    self.next.index() < Self::MAX_OPERAND
      && match &expression.kind {
        ExpressionKind::Constant(_) => true,
        ExpressionKind::Variable(variable) => self.is_local(variable),
        _ => false,
      }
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

  fn label(&mut self, label: LabelParameter, slot: Slot) {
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

  fn let_form(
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

  fn list(&mut self, items: Vec<(Argument, Expression)>) {
    let count = items.len();

    let shape = self.arguments(items, None);

    if self.calls[shape].is_simple() {
      self.calls.pop();
      self.emit(Instruction::List(count));
    } else {
      self.emit(Instruction::ListWith(shape));
    }
  }

  fn list_pattern(
    &mut self,
    items: Vec<Pattern>,
    rest: Option<Box<Pattern>>,
    slot: Slot,
    failures: &mut Vec<Jump>,
  ) {
    let list = if items.is_empty() {
      if rest.is_some() {
        self.emit(Instruction::Load(slot));
        self.emit(Instruction::IsList);
        failures.push(self.jump_if_false(Operand::Stack));
      }

      slot
    } else {
      let list = match rest.as_deref() {
        Some(Pattern::Variable(variable)) if !variable.is_boxed() => {
          variable.slot()
        }
        _ => self.slot(),
      };

      self.copy(slot, list);

      list
    };

    for item in items {
      let first = match &item {
        Pattern::Variable(variable) if !variable.is_boxed() => variable.slot(),
        _ => self.slot(),
      };

      failures.push(self.jump(Instruction::Split {
        first,
        list,
        target: Address::UNPATCHED,
      }));

      match item {
        Pattern::Variable(variable) if !variable.is_boxed() => {
          self.live(&variable);
        }
        item => self.pattern(item, first, failures),
      }
    }

    let rest = rest.map_or_else(
      || Pattern::Constant(Literal::List(Vec::new())),
      |rest| *rest,
    );

    match rest {
      Pattern::Variable(variable)
        if !variable.is_boxed() && variable.slot() == list =>
      {
        self.live(&variable);
      }
      rest => self.pattern(rest, list, failures),
    }
  }

  fn live(&mut self, variable: &Rc<Variable>) {
    if !self
      .live
      .iter()
      .any(|(other, _)| Rc::ptr_eq(other, variable))
    {
      self.live.push((variable.clone(), self.code.next()));
    }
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

  fn logical(
    &mut self,
    mut expressions: Vec<Expression>,
    connective: Connective,
    position: Position,
  ) {
    let Some(last) = expressions.pop() else {
      self.constant(&Literal::Boolean(connective == Connective::And));
      return;
    };

    let mut ends = Vec::new();
    let mut shortcuts = Vec::new();

    for expression in expressions {
      if Self::is_boolean(&expression) {
        let failures = self.branch(expression);

        match connective {
          Connective::And => shortcuts.extend(failures),
          Connective::Or => {
            shortcuts.push(self.jump(Instruction::Jump(Address::UNPATCHED)));
            self.patch_all(failures);
          }
        }

        continue;
      }

      self.expression(expression, Position::Value);
      self.emit(Instruction::Duplicate);

      let test = self.jump_if_false(Operand::Stack);

      match connective {
        Connective::And => ends.push(test),
        Connective::Or => {
          ends.push(self.jump(Instruction::Jump(Address::UNPATCHED)));
          self.patch(test);
        }
      }

      self.emit(Instruction::Pop);
    }

    if shortcuts.is_empty() {
      self.expression(last, position);
    } else {
      let shortcut = Expression {
        kind: ExpressionKind::Constant(Literal::Boolean(
          connective == Connective::Or,
        )),
        span: self.span,
      };

      ends.extend(self.finish(last, position));

      self.patch_all(shortcuts);
      self.conclude(shortcut, position);
    }

    self.patch_all(ends);
  }

  fn map_pattern(
    &mut self,
    entries: Vec<(Literal, Pattern)>,
    rest: Option<Box<Pattern>>,
    slot: Slot,
    failures: &mut Vec<Jump>,
  ) {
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

  fn match_form(
    &mut self,
    arms: Vec<(Pattern, Expression)>,
    value: Expression,
    position: Position,
  ) {
    self.temporary(|this| {
      let slot = match &value.kind {
        ExpressionKind::Variable(variable)
          if this.is_local(variable) && !variable.assigned.get() =>
        {
          variable.slot()
        }
        _ => {
          this.assign(value, this.next);
          this.slot()
        }
      };

      let ends = this.arms(arms, slot, position);

      this.emit(Instruction::NoMatch(slot));

      this.patch_all(ends);
    });
  }

  fn named(&mut self, named: NamedLoop, position: Position) {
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

  fn operand(&mut self, expression: Expression) -> Operand {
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
    let simple = self.is_simple(&right);

    (self.held(left, simple), self.operand(right))
  }

  fn or_pattern(
    &mut self,
    patterns: Vec<Pattern>,
    slot: Slot,
    failures: &mut Vec<Jump>,
  ) {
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

  fn parameter(&mut self, pattern: Pattern, slot: Slot) {
    if let Pattern::Variable(variable) = pattern {
      variable.slot.set(Some(slot));

      if variable.is_boxed() {
        self.emit(Instruction::Cell(slot));
      }

      self.live(&variable);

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
        self.list_pattern(items, rest, slot, failures);
      }
      Pattern::Map { entries, rest } => {
        self.map_pattern(entries, rest, slot, failures);
      }
      Pattern::Or(patterns) => {
        self.or_pattern(patterns, slot, failures);
      }
      Pattern::Variable(variable) if !variable.is_boxed() => {
        self.copy(slot, variable.slot());
        self.live(&variable);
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

    debug_assert_eq!(
      Verifier::verify(environment.structures(), &prototype),
      Ok(())
    );

    environment.prototype(prototype)
  }

  fn push(&mut self, instruction: Instruction) -> Address {
    self.spans.push(self.span);
    self.code.push(instruction)
  }

  fn release(&mut self, next: Slot) {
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

  fn store(&mut self, variable: &Rc<Variable>) {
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

  fn subpattern(&mut self, pattern: Pattern, failures: &mut Vec<Jump>) {
    let slot = self.slot();

    self.emit(Instruction::Store(slot));

    grow(|| self.pattern(pattern, slot, failures));
  }

  fn temporary<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
    let next = self.next;

    let value = f(self);

    self.release(next);

    self.next = next;

    value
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
