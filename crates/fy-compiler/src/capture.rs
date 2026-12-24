#[derive(Clone, Copy, Debug)]
pub enum Capture {
  Capture(usize),
  Slot(usize),
}
