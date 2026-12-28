use super::*;

pub(crate) struct Binding {
  pub(crate) fallback: String,
  pub(crate) names: Vec<(String, Kind)>,
  pub(crate) pattern: String,
  pub(crate) value: String,
}
