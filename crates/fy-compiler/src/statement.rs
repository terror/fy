use super::*;

pub(crate) struct Statement<'d> {
  pub(crate) datum: Cow<'d, Datum>,
  pub(crate) expansion: Option<Rc<Expansion>>,
}

impl<'d> Statement<'d> {
  pub(crate) fn sequence(
    data: Vec<Cow<'d, Datum>>,
    expansion: Option<&Rc<Expansion>>,
  ) -> Vec<Self> {
    data
      .into_iter()
      .map(|datum| Self {
        datum,
        expansion: expansion.cloned(),
      })
      .collect()
  }
}
