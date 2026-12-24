use super::*;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(crate) struct Language;

impl rowan::Language for Language {
  type Kind = SyntaxKind;

  fn kind_from_raw(raw: rowan::SyntaxKind) -> SyntaxKind {
    SyntaxKind::ALL[usize::from(raw.0)]
  }

  fn kind_to_raw(kind: SyntaxKind) -> rowan::SyntaxKind {
    kind.into()
  }
}
