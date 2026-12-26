use super::*;

#[derive(Default, Deserialize)]
pub(crate) struct Options {
  #[serde(default)]
  pub(crate) lints: Levels,
}

impl Options {
  pub(crate) fn read(
    params: &serde_json::Value,
  ) -> Result<Self, serde_json::Error> {
    match params.get("initializationOptions") {
      None | Some(serde_json::Value::Null) => Ok(Self::default()),
      Some(value) => serde_json::from_value(value.clone()),
    }
  }
}
