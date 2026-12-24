use super::*;

#[derive(Clone, Copy, Debug)]
pub struct Short<I> {
  index: u16,
  marker: PhantomData<I>,
}

impl<I: Id> Short<I> {
  pub fn new(id: I) -> Option<Self> {
    Some(Self {
      index: u16::try_from(id.index()).ok()?,
      marker: PhantomData,
    })
  }

  #[inline]
  pub fn widen(self) -> I {
    I::from_bits(self.index.into())
  }
}
