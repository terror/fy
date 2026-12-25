#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Kind {
  Boolean,
  Function,
  Integer,
  List,
  Map,
  Point,
  String,
}

impl Kind {
  pub(crate) const ALL: [Self; 7] = [
    Self::Integer,
    Self::Boolean,
    Self::List,
    Self::Map,
    Self::String,
    Self::Point,
    Self::Function,
  ];
}
