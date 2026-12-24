use super::*;

#[derive(Clone, Debug)]
pub struct Structure {
  pub constructor: Option<PrototypeId>,
  pub fields: Table<FieldId, NameId>,
  pub name: String,
  pub positional: usize,
}
