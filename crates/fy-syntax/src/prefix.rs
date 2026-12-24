#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Prefix {
  Quasiquote,
  Quote,
  Splice,
  Unquote,
}

impl Prefix {
  pub const ALL: &[Self] =
    &[Self::Quasiquote, Self::Quote, Self::Splice, Self::Unquote];

  pub fn text(self) -> &'static str {
    match self {
      Self::Quasiquote => "`",
      Self::Quote => "'",
      Self::Splice => ",@",
      Self::Unquote => ",",
    }
  }
}
