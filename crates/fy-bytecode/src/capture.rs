use super::*;

#[derive(Clone, Copy, Debug)]
pub enum Capture {
  Capture(CaptureId),
  Slot(Slot),
}
