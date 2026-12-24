use super::*;

#[derive(Debug)]
pub struct CallShape {
  pub arguments: Vec<Argument>,
  pub name: Option<usize>,
}

impl CallShape {
  pub fn is_simple(&self) -> bool {
    self
      .arguments
      .iter()
      .all(|argument| *argument == Argument::Positional)
  }
}
