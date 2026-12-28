#[derive(Clone, Copy, Debug)]
pub struct Layout {
  pub cell: u64,
  pub closure: u64,
  pub constant: u64,
  pub empty: u64,
  pub instance: u64,
  pub integer: u64,
  pub nan: u64,
  pub nil: u64,
  pub no: u64,
  pub object: u64,
  pub pair: u64,
  pub undefined: u64,
  pub yes: u64,
}

impl Layout {
  pub(crate) fn is_float(self, bits: u64) -> bool {
    bits >> 48 < self.constant
  }

  pub(crate) fn is_integer(self, bits: u64) -> bool {
    bits >> 48 == self.integer
  }

  pub(crate) fn is_object(self, bits: u64) -> bool {
    bits >> 48 == self.object
  }
}
