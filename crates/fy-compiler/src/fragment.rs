use super::*;

pub(crate) type Fragments = BTreeMap<Name, Fragment>;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Fragment {
  Many(Vec<Self>),
  One(Datum),
}
