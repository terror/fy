use super::*;

#[derive(Debug)]
pub(crate) struct Raised(pub(crate) Value);

impl Raised {
  pub(crate) fn error<T>(message: impl Into<String>) -> Result<T> {
    Err(Self(Value::error(message.into())))
  }

  pub(crate) fn kind<T>(expected: &str, value: &Value) -> Result<T> {
    Self::error(format!("expected {expected}, found {}", value.kind()))
  }

  pub(crate) fn message(&self) -> String {
    match &self.0 {
      Value::Instance(structure, fields) if structure.name == "Error" => {
        fields[0].text()
      }
      value => format!("uncaught {}", value.excerpt()),
    }
  }

  pub(crate) fn mismatch<T>(value: &Value) -> Result<T> {
    Self::error(format!("no pattern matches {}", value.excerpt()))
  }
}
