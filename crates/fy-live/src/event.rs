use super::*;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Event {
  Begin,
  Done {
    calls: Vec<Call>,
  },
  Output(String),
  Pause {
    calls: Vec<Call>,
    report: Report,
  },
  Report(Report),
  Stop {
    calls: Vec<Call>,
    step: u64,
    total: u64,
  },
  Value(String),
}
