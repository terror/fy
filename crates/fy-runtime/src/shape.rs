use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum Shape {
  Field,
  Method,
  Object(usize),
}

impl From<&Member> for Shape {
  fn from(member: &Member) -> Self {
    match member {
      Member::Field { .. } => Self::Field,
      Member::Method(_) => Self::Method,
      Member::Object { class, .. } => Self::Object(class.index()),
    }
  }
}
