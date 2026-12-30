use super::*;

pub(crate) struct Bridge<'a> {
  pub(crate) vm: &'a mut Vm,
}

impl Bridge<'_> {
  pub(crate) fn leaf_value(
    &mut self,
    instruction: Instruction,
    window: &[Value],
    [left, right, last]: [Value; 3],
  ) -> Option<Value> {
    match instruction {
      Instruction::Access(name) => {
        if self.vm.store.kind(left) == Kind::Host {
          None
        } else {
          self.vm.store.access(left, name).ok()
        }
      }
      Instruction::Binary { operator, .. }
      | Instruction::JumpUnlessBinary { operator, .. } => {
        if self.vm.store.heap.is_full(Header::Integer.size()) {
          match operator {
            Operator::Equal
            | Operator::Greater
            | Operator::GreaterOrEqual
            | Operator::Less
            | Operator::LessOrEqual => {}
            Operator::Add
            | Operator::Divide
            | Operator::Multiply
            | Operator::Quotient
            | Operator::Remainder
            | Operator::Subtract => return None,
          }
        }

        self.vm.store.binary(operator, left, right).ok()
      }
      Instruction::Cell(_) => self.vm.store.try_allocate(Object::Cell(left)),
      Instruction::Closure(id) => {
        let (closure, locals) = window.split_first().unwrap();

        let prototype = self.vm.store.prototypes[id].clone();

        let captures = self.vm.store.captures(&prototype, *closure, locals);

        self.vm.store.try_allocate(Object::Closure {
          captures: &captures,
          prototype: id,
        })
      }
      Instruction::Instance(structure) => {
        let count = self.vm.store.structures[structure].fields.len();

        self.vm.store.try_allocate(Object::Instance {
          fields: &window[window.len() - count..],
          structure,
        })
      }
      Instruction::Intrinsic { intrinsic, .. } => {
        let words =
          Store::intrinsic_words(intrinsic).unwrap_or(Header::Integer.size());

        if self.vm.store.heap.is_full(words) {
          return None;
        }

        self.vm.store.intrinsic(intrinsic, [left, right, last]).ok()
      }
      Instruction::IsList => {
        Some(Value::boolean(self.vm.store.kind(left) == Kind::List))
      }
      Instruction::IsMap => {
        Some(Value::boolean(self.vm.store.kind(left) == Kind::Map))
      }
      Instruction::IsRecord => {
        Some(Value::boolean(self.vm.store.is_record(left)))
      }
      Instruction::List(count) => {
        if self.vm.store.heap.is_full(count * Header::Pair.size()) {
          return None;
        }

        Some(self.vm.store.list(&window[window.len() - count..]))
      }
      Instruction::StoreCapture(_) | Instruction::StoreCell(_) => {
        self.vm.store.heap.set_cell(left.address(), right);

        Some(Value::NIL)
      }
      Instruction::Test(structure) => {
        Some(Value::boolean(self.vm.store.is_instance(left, structure)))
      }
      _ => unreachable!("{instruction:?} is not a leaf"),
    }
  }
}

impl Host for Bridge<'_> {
  type Value = Value;

  fn leaf(
    &mut self,
    prototype: PrototypeId,
    address: Address,
    window: &[u64],
    operands: [u64; 3],
  ) -> Option<u64> {
    let instruction = self.vm.store.prototypes[prototype].code[address];

    self
      .leaf_value(
        instruction,
        bytemuck::cast_slice(window),
        operands.map(Value::from_bits),
      )
      .map(Value::bits)
  }

  fn memory(&mut self) -> Memory<'_> {
    self.vm.store.heap.memory()
  }

  fn registers(&mut self) -> Registers<'_, Value> {
    Registers {
      constants: self.vm.store.constants.iter().as_slice(),
      frames: &mut self.vm.frames,
      frames_limit: Vm::MAX_FRAMES,
      globals: self.vm.store.globals.iter_mut().into_slice(),
      roots: &mut self.vm.store.roots,
      roots_limit: Vm::MAX_ROOTS,
    }
  }
}
