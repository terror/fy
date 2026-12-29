#[derive(Clone, Debug, PartialEq)]
pub enum Origin {
  Main,
  Module(String),
  Prelude,
}

impl Origin {
  const LIBRARY: &str = "fy/";

  pub fn is_builtin(&self) -> bool {
    match self {
      Self::Main => false,
      Self::Module(module) => module.starts_with(Self::LIBRARY),
      Self::Prelude => true,
    }
  }
}
