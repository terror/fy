use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Flow {
  Continue,
  End,
  Resume,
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
      | Instruction::Iterate(_)
      | Instruction::JumpIfFalse { .. }
      | Instruction::JumpUnless { .. }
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
      Instruction::AssignField(_)
      | Instruction::Call(_)
      | Instruction::CallWith(_)
      | Instruction::EndHandler
      | Instruction::Find(_)
      | Instruction::Handler(_)
      | Instruction::Interpolate(_)
      | Instruction::Invoke(_)
      | Instruction::ListWith(_)
      | Instruction::Map(_)
      | Instruction::TailCall(_)
      | Instruction::TailCallWith(_)
      | Instruction::TailInvoke(_)
      | Instruction::With(_)
      | Instruction::Without(_) => Self::Resume,
      Instruction::Jump(_)
      | Instruction::Loop(_)
      | Instruction::NoMatch(_)
      | Instruction::Raise
      | Instruction::Return(_) => Self::End,
    }
  }
}
