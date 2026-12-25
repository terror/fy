use super::*;

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct Entry {
  pub(crate) code: *const u8,
  pub(crate) parameters: usize,
  pub(crate) size: usize,
}

impl Entry {
  pub(crate) const EMPTY: Self = Self {
    code: ptr::null(),
    parameters: usize::MAX,
    size: 0,
  };
}
