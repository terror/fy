use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Unpacked {
  Accessor(NameId),
  Boolean(bool),
  EmptyList,
  Float(f64),
  Function(FunctionId),
  Integer(i64),
  Nil,
  Object(u64),
  Slot(NameId),
  Structure(StructureId),
  Symbol(NameId),
  Undefined,
}
