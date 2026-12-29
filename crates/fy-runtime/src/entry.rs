use super::*;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum Entry {
  Call {
    arguments: Vec<Plain>,
    module: Option<String>,
    name: String,
  },
  Fail(String),
  Function(String),
  Input(Option<String>),
  Interrupt(Option<u64>),
  Limits {
    fuel: Option<u64>,
    memory: Option<usize>,
  },
  Loans(Vec<(String, usize)>),
  Module {
    #[cfg_attr(feature = "serde", serde(default))]
    functions: Vec<String>,
    name: String,
    source: Option<String>,
  },
  Raise(Plain),
  Return(Plain),
  Run {
    module: Option<String>,
    name: String,
    source: String,
  },
  Start {
    names: Vec<String>,
    seed: u64,
  },
  Type {
    members: Vec<(String, Shape)>,
    name: String,
  },
}
