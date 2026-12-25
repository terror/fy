use super::*;

#[derive(Clone, Copy, Debug)]
pub struct Config {
  pub nursery: usize,
  pub stress: bool,
  pub threshold: Option<u32>,
}

impl Default for Config {
  fn default() -> Self {
    Self {
      nursery: Heap::NURSERY,
      stress: false,
      threshold: Some(if cfg!(test) { 0 } else { 1 << 14 }),
    }
  }
}
