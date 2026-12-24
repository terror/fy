use super::*;

#[derive(Debug)]
pub(crate) struct Raised(pub(crate) Value);

impl Raised {
  pub(crate) fn error<T>(message: impl Into<String>) -> Result<T> {
    Err(Self(Value::Error(message.into())))
  }

  pub(crate) fn kind<T>(expected: &str, value: &Value) -> Result<T> {
    Self::error(format!("expected {expected}, found {}", value.kind()))
  }

  pub(crate) fn message(&self) -> String {
    match &self.0 {
      Value::Error(message) => message.clone(),
      value => format!("uncaught {value}"),
    }
  }
}
