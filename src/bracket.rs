use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Bracket {
  Curly,
  Round,
  Square,
}

impl Bracket {
  pub(crate) fn close(self) -> char {
    match self {
      Self::Curly => '}',
      Self::Round => ')',
      Self::Square => ']',
    }
  }

  pub(crate) fn from_kind(kind: SyntaxKind) -> Option<Self> {
    match kind {
      SyntaxKind::Form => Some(Self::Round),
      SyntaxKind::List => Some(Self::Square),
      SyntaxKind::Map => Some(Self::Curly),
      _ => None,
    }
  }

  pub(crate) fn from_open(c: char) -> Option<Self> {
    match c {
      '(' => Some(Self::Round),
      '[' => Some(Self::Square),
      '{' => Some(Self::Curly),
      _ => None,
    }
  }

  pub(crate) fn kind(self) -> SyntaxKind {
    match self {
      Self::Curly => SyntaxKind::Map,
      Self::Round => SyntaxKind::Form,
      Self::Square => SyntaxKind::List,
    }
  }

  pub(crate) fn open(self) -> char {
    match self {
      Self::Curly => '{',
      Self::Round => '(',
      Self::Square => '[',
    }
  }
}
