use super::*;

#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
  Global { assignable: bool, index: GlobalId },
  Host,
  Macro(Rc<Transformer>),
  Module(String),
  Structure(StructureId),
}

impl Binding {
  pub(crate) fn imported(&self) -> Self {
    match self {
      Self::Global { index, .. } => Self::Global {
        assignable: false,
        index: *index,
      },
      binding => binding.clone(),
    }
  }
}
