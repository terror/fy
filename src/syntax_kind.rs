#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(u16)]
pub(crate) enum SyntaxKind {
  Accessor,
  Ampersand,
  Arm,
  Arrow,
  Boolean,
  Closer,
  Colon,
  Comment,
  DatumComment,
  DatumCommentMarker,
  Dot,
  Ellipsis,
  Error,
  Escape,
  Float,
  Form,
  Hole,
  Integer,
  Label,
  List,
  Map,
  Nil,
  Opener,
  Pair,
  Path,
  Prefix,
  Prefixed,
  RawString,
  Root,
  Spread,
  String,
  StringClose,
  StringOpen,
  StringText,
  Symbol,
  Whitespace,
}

impl SyntaxKind {
  pub(crate) const ALL: &[Self] = &[
    Self::Accessor,
    Self::Ampersand,
    Self::Arm,
    Self::Arrow,
    Self::Boolean,
    Self::Closer,
    Self::Colon,
    Self::Comment,
    Self::DatumComment,
    Self::DatumCommentMarker,
    Self::Dot,
    Self::Ellipsis,
    Self::Error,
    Self::Escape,
    Self::Float,
    Self::Form,
    Self::Hole,
    Self::Integer,
    Self::Label,
    Self::List,
    Self::Map,
    Self::Nil,
    Self::Opener,
    Self::Pair,
    Self::Path,
    Self::Prefix,
    Self::Prefixed,
    Self::RawString,
    Self::Root,
    Self::Spread,
    Self::String,
    Self::StringClose,
    Self::StringOpen,
    Self::StringText,
    Self::Symbol,
    Self::Whitespace,
  ];

  pub(crate) fn is_trivia(self) -> bool {
    matches!(self, Self::Comment | Self::DatumComment | Self::Whitespace)
  }
}

impl From<SyntaxKind> for rowan::SyntaxKind {
  fn from(kind: SyntaxKind) -> Self {
    Self(kind as u16)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn all_is_ordered_by_discriminant() {
    for (i, kind) in SyntaxKind::ALL.iter().enumerate() {
      assert_eq!(usize::from(rowan::SyntaxKind::from(*kind).0), i);
    }

    assert_eq!(SyntaxKind::ALL.last(), Some(&SyntaxKind::Whitespace));
  }
}
