#[derive(Clone, Copy, Debug)]
pub struct Config {
  pub stress: bool,
  pub threshold: Option<u32>,
}

impl Default for Config {
  fn default() -> Self {
    Self {
      stress: false,
      threshold: Some(if cfg!(test) { 0 } else { 1 << 14 }),
    }
  }
}
