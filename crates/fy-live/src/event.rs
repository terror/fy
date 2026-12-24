use super::*;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Event {
  Begin,
  Done { paused: bool },
  Output(String),
  Pause { calls: Vec<Call>, report: Report },
  Report(Report),
  Value(String),
}
