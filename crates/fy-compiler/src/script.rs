use super::*;

#[derive(Debug)]
pub struct Script {
  pub internal: bool,
  pub name: String,
  pub text: Rc<str>,
}
