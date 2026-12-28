#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Connective {
  And,
  Or,
}

impl Connective {
  pub(crate) fn passes(self) -> bool {
    match self {
      Self::And => true,
      Self::Or => false,
    }
  }
}
