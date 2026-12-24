use super::*;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum Entry {
  Fail(String),
  Function(String),
  Input(Option<String>),
  Module {
    name: String,
    source: Option<String>,
  },
  Return(Plain),
  Run {
    name: String,
    source: String,
  },
}
