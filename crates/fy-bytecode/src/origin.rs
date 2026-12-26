#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
  Main,
  Module(String),
  Prelude,
}
