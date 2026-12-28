use super::*;

pub struct Registers<'a, T> {
  pub constants: &'a [T],
  pub frames: &'a mut Vec<Frame>,
  pub frames_limit: usize,
  pub globals: &'a mut [T],
  pub roots: &'a mut Vec<T>,
  pub roots_limit: usize,
}
