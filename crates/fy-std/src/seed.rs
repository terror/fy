use super::*;

#[derive(Clone)]
pub(crate) struct Seed(Rc<Cell<u64>>);

impl Seed {
  pub(crate) fn below(&self, limit: u64) -> u64 {
    let excess = (u64::MAX % limit + 1) % limit;

    loop {
      let value = self.next();

      if value <= u64::MAX - excess {
        return value % limit;
      }
    }
  }

  pub(crate) fn float(&self) -> f64 {
    f64::from_bits(self.next() >> 12 | 0x3ff << 52) - 1.0
  }

  pub(crate) fn new() -> Self {
    Self(Rc::new(Cell::new(RandomState::new().hash_one(0))))
  }

  fn next(&self) -> u64 {
    let state = self.0.get().wrapping_add(0x9e37_79b9_7f4a_7c15);

    self.0.set(state);

    let mixed = (state ^ state >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mixed = (mixed ^ mixed >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);

    mixed ^ mixed >> 31
  }

  pub(crate) fn set(&self, seed: i64) {
    self.0.set(seed.cast_unsigned());
  }
}
