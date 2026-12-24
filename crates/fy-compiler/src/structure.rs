#[derive(Clone, Debug)]
pub struct Structure {
  pub constructor: usize,
  pub fields: Vec<usize>,
  pub name: String,
  pub positional: usize,
}
