use super::*;

#[derive(Clone, Copy, Debug)]
pub enum Context<'a> {
  Call(&'a Call),
  Main,
  Module(&'a str),
}
