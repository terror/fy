#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
  Boolean,
  Integer,
  List,
  Map,
  String,
}

impl Kind {
  pub(crate) const ALL: [Self; 5] = [
    Self::Integer,
    Self::Boolean,
    Self::List,
    Self::Map,
    Self::String,
  ];
}
