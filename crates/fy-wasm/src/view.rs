use super::*;

#[derive(Debug, PartialEq, Serialize, Tsify)]
pub struct View {
  pub count: i64,
  pub hue: f64,
  pub problems: Vec<Problem>,
  pub title: String,
}
