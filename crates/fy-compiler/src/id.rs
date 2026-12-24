pub trait Id: Copy {
  fn from_bits(bits: u32) -> Self;

  fn index(self) -> usize;

  fn new(index: usize) -> Self;
}
