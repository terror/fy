pub(crate) struct Survivors {
  pub(crate) base: u64,
  pub(crate) start: usize,
  pub(crate) words: Vec<u64>,
}

impl Survivors {
  pub(crate) fn next(&self) -> u64 {
    self.base + u64::try_from(self.words.len()).unwrap()
  }
}
