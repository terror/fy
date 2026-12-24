use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
  Global { assignable: bool, index: GlobalId },
  Host,
  Macro(Rc<Transformer>),
  Module(String),
  Structure(StructureId),
}
