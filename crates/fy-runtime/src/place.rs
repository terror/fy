use super::*;

#[derive(Clone, Copy, Debug)]
pub(crate) enum Place {
  Capture { capture: CaptureId, closure: usize },
  Root(usize),
}
