use super::*;

type Result<T = (), E = VerifyError> = std::result::Result<T, E>;

pub struct Verifier<'a> {
  address: Address,
  heights: BTreeMap<Address, usize>,
  pending: Vec<Address>,
  prototype: &'a Prototype,
  state: VerifierState,
  states: BTreeMap<Address, VerifierState>,
  structures: &'a Table<StructureId, Structure>,
  targets: BTreeSet<Address>,
}

impl<'a> Verifier<'a> {
  fn call(&mut self, shape: CallId, extra: usize) -> Result {
    let shape =
      self
        .prototype
        .calls
        .get(shape)
        .context(verify_error::Table {
          address: self.address,
        })?;

    self.replace(shape.arguments.len() + extra)
  }

  fn capture(&self, capture: CaptureId) -> Result {
    ensure! {
      self.prototype.captures.get(capture).is_some(),
      verify_error::Table { address: self.address },
    }

    Ok(())
  }

  fn enter(&mut self, target: Address, state: VerifierState) -> Result {
    ensure! {
      self.prototype.code.get(target).is_some(),
      verify_error::End,
    }

    let merged = match self.states.get(&target) {
      None => state,
      Some(known) => {
        ensure! {
          known.handlers == state.handlers && known.stack == state.stack,
          verify_error::Merge { address: target },
        }

        let written = known
          .written
          .iter()
          .zip(&state.written)
          .map(|(a, b)| *a && *b)
          .collect::<Vec<bool>>();

        if written == known.written {
          return Ok(());
        }

        VerifierState { written, ..state }
      }
    };

    self.states.insert(target, merged);

    self.pending.push(target);

    Ok(())
  }

  fn entries(&mut self, entries: EntriesId, extra: usize) -> Result {
    let entries =
      self
        .prototype
        .entries
        .get(entries)
        .context(verify_error::Table {
          address: self.address,
        })?;

    self.replace(entries.len() + extra)
  }

  pub fn heights(
    structures: &'a Table<StructureId, Structure>,
    prototype: &'a Prototype,
  ) -> Result<BTreeMap<Address, usize>> {
    let parameters = prototype.positional
      + usize::from(prototype.rest)
      + prototype.labels.len();

    let state = VerifierState {
      handlers: 0,
      stack: 0,
      written: (0..prototype.locals)
        .map(|slot| slot < parameters)
        .collect(),
    };

    let mut verifier = Self {
      address: Address::FIRST,
      heights: BTreeMap::new(),
      pending: Vec::new(),
      prototype,
      state: state.clone(),
      states: BTreeMap::new(),
      structures,
      targets: prototype
        .code
        .iter()
        .filter_map(|instruction| instruction.target())
        .collect(),
    };

    verifier.enter(Address::FIRST, state)?;

    while let Some(address) = verifier.pending.pop() {
      verifier.walk(address)?;
    }

    Ok(verifier.heights)
  }

  fn jump(&mut self, target: Address) -> Result {
    self.enter(target, self.state.clone())
  }

  fn operand(&mut self, operand: Operand) -> Result {
    match operand {
      Operand::Constant(_) => Ok(()),
      Operand::Local(slot) => self.read(slot.widen()),
      Operand::Stack => self.pop(1),
    }
  }

  fn pop(&mut self, count: usize) -> Result {
    self.state.stack =
      self
        .state
        .stack
        .checked_sub(count)
        .context(verify_error::Stack {
          address: self.address,
        })?;

    Ok(())
  }

  fn push(&mut self, count: usize) {
    self.state.stack += count;
  }

  fn read(&self, slot: Slot) -> Result {
    let written = self.state.written.get(slot.index()).context(
      verify_error::SlotRange {
        address: self.address,
        slot,
      },
    )?;

    ensure! {
      *written,
      verify_error::SlotRead { address: self.address, slot },
    }

    Ok(())
  }

  fn replace(&mut self, count: usize) -> Result {
    self.pop(count)?;
    self.push(1);

    Ok(())
  }

  fn step(&mut self, instruction: Instruction) -> Result<bool> {
    match instruction {
      Instruction::Access(_)
      | Instruction::Field(_)
      | Instruction::IsList
      | Instruction::IsMap
      | Instruction::IsRecord
      | Instruction::Test(_)
      | Instruction::Unbox(_) => self.replace(1)?,
      Instruction::AssignField(_) => self.pop(2)?,
      Instruction::AssignGlobal(_)
      | Instruction::Define(_)
      | Instruction::Pop => self.pop(1)?,
      Instruction::Binary {
        left, right, to, ..
      } => {
        self.operand(right)?;
        self.operand(left)?;
        self.target(to)?;
      }
      Instruction::Call(count) | Instruction::TailCall(count) => {
        self.replace(count + 1)?;
      }
      Instruction::CallWith(shape)
      | Instruction::Invoke(shape)
      | Instruction::TailCallWith(shape)
      | Instruction::TailInvoke(shape) => self.call(shape, 1)?,
      Instruction::Capture(capture) => {
        self.capture(capture)?;
        self.push(1);
      }
      Instruction::Cell(slot) => self.read(slot)?,
      Instruction::Closure(_)
      | Instruction::Constant(_)
      | Instruction::Defined(_)
      | Instruction::Global(_) => self.push(1),
      Instruction::Duplicate => {
        self.pop(1)?;
        self.push(2);
      }
      Instruction::EndHandler => {
        self.state.handlers = self.state.handlers.checked_sub(1).context(
          verify_error::Handler {
            address: self.address,
          },
        )?;
      }
      Instruction::Find(target) => {
        self.pop(2)?;
        self.jump(target)?;
        self.push(1);
      }
      Instruction::Handler(target) => {
        self.enter(
          target,
          VerifierState {
            stack: self.state.stack + 1,
            ..self.state.clone()
          },
        )?;

        self.state.handlers += 1;
      }
      Instruction::Instance(structure) => {
        self.replace(self.structures[structure].fields.len())?;
      }
      Instruction::Interpolate(count) | Instruction::List(count) => {
        self.replace(count)?;
      }
      Instruction::Intrinsic {
        intrinsic,
        left,
        right,
        to,
      } => {
        if intrinsic.arity() == 3 {
          self.pop(1)?;
        }

        if intrinsic.arity() > 1 {
          self.operand(right)?;
        }

        self.operand(left)?;
        self.target(to)?;
      }
      Instruction::Iterate(target) => {
        self.pop(1)?;
        self.jump(target)?;
        self.push(2);
      }
      Instruction::Jump(target) | Instruction::Loop(target) => {
        self.jump(target)?;
        return Ok(false);
      }
      Instruction::JumpUnless {
        operand, target, ..
      } => {
        self.operand(operand)?;
        self.jump(target)?;
      }
      Instruction::JumpUnlessBinary {
        left,
        right,
        target,
        ..
      } => {
        self.operand(right)?;
        self.operand(left)?;
        self.jump(target)?;
      }
      Instruction::ListWith(shape) => self.call(shape, 0)?,
      Instruction::Load(slot) | Instruction::Supplied(slot) => {
        self.read(slot)?;
        self.push(1);
      }
      Instruction::Map(entries) => self.entries(entries, 0)?,
      Instruction::Move { from, to } => {
        self.operand(from)?;
        self.write(to.widen())?;
      }
      Instruction::NoMatch(slot) => {
        self.read(slot)?;
        return Ok(false);
      }
      Instruction::Raise => {
        self.pop(1)?;
        return Ok(false);
      }
      Instruction::Return(operand) => {
        ensure! {
          self.state.handlers == 0,
          verify_error::Handler { address: self.address },
        }

        self.operand(operand)?;

        return Ok(false);
      }
      Instruction::Split {
        first,
        list,
        target,
      } => {
        self.read(list)?;
        self.jump(target)?;
        self.write(first)?;
      }
      Instruction::Store(slot) => {
        self.pop(1)?;
        self.write(slot)?;
      }
      Instruction::StoreCapture(capture) => {
        self.pop(1)?;
        self.capture(capture)?;
      }
      Instruction::StoreCell(slot) => {
        self.pop(1)?;
        self.read(slot)?;
      }
      Instruction::Undefine(slot) => self.write(slot)?,
      Instruction::With(entries) => self.entries(entries, 1)?,
      Instruction::Without(entries) => {
        ensure! {
          self.prototype.entries.get(entries).is_some(),
          verify_error::Table { address: self.address },
        }

        self.replace(1)?;
      }
    }

    Ok(true)
  }

  fn target(&mut self, target: Target) -> Result {
    match target {
      Target::Local(slot) => self.write(slot.widen()),
      Target::Stack => {
        self.push(1);
        Ok(())
      }
    }
  }

  pub fn verify(
    structures: &'a Table<StructureId, Structure>,
    prototype: &'a Prototype,
  ) -> Result {
    Self::heights(structures, prototype).map(|_| ())
  }

  fn walk(&mut self, start: Address) -> Result {
    self.address = start;
    self.state = self.states[&start].clone();

    loop {
      let instruction = *self
        .prototype
        .code
        .get(self.address)
        .context(verify_error::End)?;

      self.heights.insert(self.address, self.state.stack);

      if !self.step(instruction)? {
        return Ok(());
      }

      self.address = self.address.next();

      if self.targets.contains(&self.address) {
        return self.jump(self.address);
      }
    }
  }

  fn write(&mut self, slot: Slot) -> Result {
    *self.state.written.get_mut(slot.index()).context(
      verify_error::SlotRange {
        address: self.address,
        slot,
      },
    )? = true;

    Ok(())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn verify() {
    #[track_caller]
    fn case(code: &[Instruction], expected: Result) {
      let prototype = Prototype {
        calls: Table::default(),
        captures: Table::default(),
        code: code.to_vec().into(),
        entries: Table::default(),
        free: Vec::new(),
        labels: Vec::new(),
        locals: 1,
        name: String::new(),
        names: Vec::new(),
        positional: 0,
        rest: false,
        script: Rc::new(Script {
          name: "foo".into(),
          origin: Origin::Main,
          text: "".into(),
        }),
        spans: Table::default(),
        toplevel: true,
        variables: Vec::new(),
      };

      assert_eq!(Verifier::verify(&Table::default(), &prototype), expected);
    }

    let address = Address::new;
    let constant = Instruction::Constant(ConstantId::FIRST);
    let load = Instruction::Load(Slot::FIRST);
    let end = Instruction::Return(Operand::Stack);
    let store = Instruction::Store(Slot::FIRST);

    let jump = |target| Instruction::JumpUnless {
      expected: true,
      operand: Operand::Stack,
      target: address(target),
    };

    case(&[constant, store, load, end], Ok(()));
    case(&[constant], Err(VerifyError::End));
    case(
      &[Instruction::Jump(Address::UNPATCHED)],
      Err(VerifyError::End),
    );
    case(
      &[Instruction::EndHandler],
      Err(VerifyError::Handler {
        address: address(0),
      }),
    );
    case(
      &[Instruction::Handler(address(2)), constant, end],
      Err(VerifyError::Merge {
        address: address(2),
      }),
    );
    case(
      &[constant, jump(3), constant, constant, end],
      Err(VerifyError::Merge {
        address: address(3),
      }),
    );
    case(
      &[constant, jump(4), constant, store, load, end],
      Err(VerifyError::SlotRead {
        address: address(4),
        slot: Slot::FIRST,
      }),
    );
    case(
      &[Instruction::Undefine(Slot::new(1))],
      Err(VerifyError::SlotRange {
        address: address(0),
        slot: Slot::new(1),
      }),
    );
    case(
      &[end],
      Err(VerifyError::Stack {
        address: address(0),
      }),
    );
    case(
      &[Instruction::Capture(CaptureId::FIRST)],
      Err(VerifyError::Table {
        address: address(0),
      }),
    );
  }
}
