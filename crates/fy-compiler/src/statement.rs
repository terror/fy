use super::*;

pub(crate) struct Statement<'d> {
  pub(crate) datum: Cow<'d, Datum>,
  pub(crate) expansions: Vec<Expansion>,
}
