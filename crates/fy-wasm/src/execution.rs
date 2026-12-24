use super::*;

#[derive(Debug, PartialEq, Serialize, Tsify)]
pub struct Execution {
  pub output: String,
  pub problems: Vec<Problem>,
  pub value: Option<String>,
}
