use super::*;

impl<E: Environment> Generator<'_, E> {
  pub(super) fn arms(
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

  pub(super) fn destructure(&mut self, pattern: Pattern, slot: Slot) {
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
      let list = self.slot();

      self.emit(Instruction::Load(slot));
      self.emit(Instruction::Store(list));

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

    self.pattern(rest, list, failures);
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

  pub(super) fn match_form(
    &mut self,
    arms: Vec<(Pattern, Expression)>,
    value: Expression,
    position: Position,
  ) {
    self.temporary(|this| {
      this.expression(value, Position::Value);

      let slot = this.slot();

      this.emit(Instruction::Store(slot));

      let ends = this.arms(arms, slot, position);

      this.emit(Instruction::NoMatch(slot));

      this.patch_all(ends);
    });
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

  pub(super) fn parameter(&mut self, pattern: Pattern, slot: Slot) {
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
      Pattern::Variable(variable) => {
        self.emit(Instruction::Load(slot));
        self.store(&variable);
      }
    }
  }

  fn subpattern(&mut self, pattern: Pattern, failures: &mut Vec<Jump>) {
    let slot = self.slot();

    self.emit(Instruction::Store(slot));

    grow(|| self.pattern(pattern, slot, failures));
  }
}
