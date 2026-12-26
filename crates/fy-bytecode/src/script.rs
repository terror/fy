use super::*;

#[derive(Debug)]
pub struct Script {
  pub name: String,
  pub origin: Origin,
  pub text: Arc<str>,
}
