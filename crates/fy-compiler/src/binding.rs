#[derive(Clone, Debug, PartialEq)]
pub enum Binding {
  Global { assignable: bool, index: usize },
  Host,
  Module(String),
  Structure(usize),
}
