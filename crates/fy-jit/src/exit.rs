use super::*;

#[derive(Clone, Copy, Debug)]
pub enum Exit {
  Finished,
  Step(Frame),
}
