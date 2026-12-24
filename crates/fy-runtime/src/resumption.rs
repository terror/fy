use super::*;

pub(crate) enum Resumption {
  Abort,
  Continue(Frame),
  Finish,
}
