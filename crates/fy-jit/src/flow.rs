use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Flow {
  Call,
  Continue,
  End,
  Fail,
  Step,
}

impl Flow {
  pub(crate) fn is_interpreted(self) -> bool {
    match self {
      Self::Call | Self::Continue | Self::End => false,
      Self::Fail | Self::Step => true,
    }
  }

  pub(crate) fn is_resumed(self) -> bool {
    match self {
      Self::Call | Self::Step => true,
      Self::Continue | Self::End | Self::Fail => false,
    }
  }
}

impl From<Instruction> for Flow {
  fn from(instruction: Instruction) -> Self {
    match instruction {
      Instruction::Access(_)
      | Instruction::AssignGlobal(_)
      | Instruction::Binary { .. }
      | Instruction::Capture(_)
      | Instruction::Cell(_)
      | Instruction::Closure(_)
      | Instruction::Constant(_)
      | Instruction::Define(_)
      | Instruction::Defined(_)
      | Instruction::Duplicate
      | Instruction::Field(_)
      | Instruction::Global(_)
      | Instruction::Instance(_)
      | Instruction::Intrinsic { .. }
      | Instruction::IsList
      | Instruction::IsMap
      | Instruction::IsRecord
      | Instruction::Iterate(_)
      | Instruction::JumpUnless { .. }
      | Instruction::JumpUnlessBinary { .. }
      | Instruction::List(_)
      | Instruction::Load(_)
      | Instruction::Move { .. }
      | Instruction::Pop
      | Instruction::Split { .. }
      | Instruction::Store(_)
      | Instruction::StoreCapture(_)
      | Instruction::StoreCell(_)
      | Instruction::Supplied(_)
      | Instruction::Test(_)
      | Instruction::Unbox(_)
      | Instruction::Undefine(_) => Self::Continue,
      Instruction::Call(_) | Instruction::TailCall(_) => Self::Call,
      Instruction::AssignField(_)
      | Instruction::CallWith(_)
      | Instruction::EndHandler
      | Instruction::Find(_)
      | Instruction::Handler(_)
      | Instruction::Interpolate(_)
      | Instruction::Invoke(_)
      | Instruction::ListWith(_)
      | Instruction::Map(_)
      | Instruction::TailCallWith(_)
      | Instruction::TailInvoke(_)
      | Instruction::With(_)
      | Instruction::Without(_) => Self::Step,
      Instruction::Jump(_) | Instruction::Loop(_) | Instruction::Return(_) => {
        Self::End
      }
      Instruction::NoMatch(_) | Instruction::Raise => Self::Fail,
    }
  }
}
