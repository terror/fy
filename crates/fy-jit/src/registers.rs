use super::*;

pub struct Registers<'a, T> {
  pub base: u64,
  pub constants: &'a [T],
  pub frames: &'a mut Vec<Frame>,
  pub frames_limit: usize,
  pub globals: &'a mut [T],
  pub heap: &'a [u64],
  pub roots: &'a mut Vec<T>,
  pub roots_limit: usize,
}
