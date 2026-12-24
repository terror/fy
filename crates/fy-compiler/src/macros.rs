#[macro_export]
macro_rules! id {
  ($name:ident) => {
    #[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
    pub struct $name(u32);

    impl $name {
      pub const FIRST: Self = Self(0);
    }

    impl $crate::Id for $name {
      #[inline]
      fn from_bits(bits: u32) -> Self {
        Self(bits)
      }

      #[inline]
      fn index(self) -> usize {
        usize::try_from(self.0).unwrap()
      }

      #[inline]
      fn new(index: usize) -> Self {
        Self(u32::try_from(index).unwrap())
      }
    }
  };
}
