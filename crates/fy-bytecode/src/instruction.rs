use super::*;

#[derive(Clone, Copy, Debug)]
pub enum Instruction {
  Access(NameId),
  AssignField(NameId),
  AssignGlobal(GlobalId),
  Binary {
    left: Operand,
    operator: Operator,
    right: Operand,
    to: Target,
  },
  Call(usize),
  CallWith(CallId),
  Capture(CaptureId),
  Cell(Slot),
  Closure(PrototypeId),
  Constant(ConstantId),
  Define(GlobalId),
  Defined(GlobalId),
  Duplicate,
  EndHandler,
  Field(FieldId),
  Find(Address),
  Global(GlobalId),
  Handler(Address),
  Instance(StructureId),
  Interpolate(usize),
  Intrinsic {
    intrinsic: Intrinsic,
    left: Operand,
    right: Operand,
    to: Target,
  },
  Invoke(CallId),
  IsList,
  IsMap,
  IsRecord,
  Iterate(Address),
  Jump(Address),
  JumpUnless {
    expected: bool,
    operand: Operand,
    target: Address,
  },
  JumpUnlessBinary {
    expected: bool,
    left: Operand,
    operator: Operator,
    right: Operand,
    target: Address,
  },
  List(usize),
  ListWith(CallId),
  Load(Slot),
  Loop(Address),
  Map(EntriesId),
  Move {
    from: Operand,
    to: Short<Slot>,
  },
  NoMatch(Slot),
  Pop,
  Raise,
  Return(Operand),
  Split {
    first: Slot,
    list: Slot,
    target: Address,
  },
  Store(Slot),
  StoreCapture(CaptureId),
  StoreCell(Slot),
  Supplied(Slot),
  TailCall(usize),
  TailCallWith(CallId),
  TailInvoke(CallId),
  Test(StructureId),
  Unbox(NameId),
  Undefine(Slot),
  With(EntriesId),
  Without(EntriesId),
}

impl Instruction {
  pub fn target(mut self) -> Option<Address> {
    self.target_mut().copied()
  }

  pub fn target_mut(&mut self) -> Option<&mut Address> {
    match self {
      Self::Find(target)
      | Self::Handler(target)
      | Self::Iterate(target)
      | Self::Jump(target)
      | Self::JumpUnless { target, .. }
      | Self::JumpUnlessBinary { target, .. }
      | Self::Loop(target)
      | Self::Split { target, .. } => Some(target),
      _ => None,
    }
  }
}
