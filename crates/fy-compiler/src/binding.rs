use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
  Global { assignable: bool, index: GlobalId },
  Host,
  Module(String),
  Structure(StructureId),
}
