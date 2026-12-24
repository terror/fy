use super::*;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Request {
  Abort,
  Evaluate {
    call: Option<usize>,
    name: String,
    source: String,
  },
  Interrupt,
  Retry(usize),
  Return {
    call: usize,
    source: String,
  },
  Travel(u64),
}
