use super::*;

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Level {
  Error,
  Off,
  #[default]
  Warning,
}
