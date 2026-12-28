use super::*;

#[derive(Clone, Debug)]
pub(crate) struct Signature {
  pub(crate) label: Option<Kind>,
  pub(crate) name: String,
  pub(crate) parameters: Vec<Kind>,
  pub(crate) recursive: bool,
  pub(crate) rest: bool,
  pub(crate) result: Kind,
}
