use super::*;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Report {
  pub diagnostics: Vec<Diagnostic>,
  pub message: String,
}

impl From<&fy_runtime::Error> for Report {
  fn from(error: &fy_runtime::Error) -> Self {
    Self {
      diagnostics: error.diagnostics().to_vec(),
      message: error.to_string(),
    }
  }
}
