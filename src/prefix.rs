#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Prefix {
  Quasiquote,
  Quote,
  Splice,
  Unquote,
}

impl Prefix {
  pub(crate) const ALL: &[Self] =
    &[Self::Quasiquote, Self::Quote, Self::Splice, Self::Unquote];

  pub(crate) fn text(self) -> &'static str {
    match self {
      Self::Quasiquote => "`",
      Self::Quote => "'",
      Self::Splice => ",@",
      Self::Unquote => ",",
    }
  }
}
