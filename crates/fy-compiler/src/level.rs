use super::*;

pub(crate) enum Level {
  Body,
  Top(BTreeSet<Name>),
}
