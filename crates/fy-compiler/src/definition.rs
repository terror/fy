use super::*;

#[derive(Clone, Debug)]
pub struct Definition {
  pub datum: Datum,
  pub index: GlobalId,
  pub name: Name,
  pub transformers: Vec<Rc<Transformer>>,
}
