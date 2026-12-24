use super::*;

#[derive(Debug)]
pub enum Restart {
  Abort,
  Retry(usize),
  Return(usize, Root),
}
