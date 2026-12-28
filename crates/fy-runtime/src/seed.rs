use super::*;

pub(crate) struct Seed {
  hasher: DefaultHasher,
  pub(crate) value: u64,
}

impl Seed {
  pub(crate) fn hasher(&self) -> DefaultHasher {
    self.hasher.clone()
  }

  pub(crate) fn new(value: u64) -> Self {
    let mut hasher = DefaultHasher::new();

    hasher.write_u64(value);

    Self { hasher, value }
  }

  pub(crate) fn random() -> Self {
    Self::new(RandomState::new().build_hasher().finish())
  }
}
