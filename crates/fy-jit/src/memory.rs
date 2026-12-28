pub struct Memory<'a> {
  pub base: u64,
  pub limit: usize,
  pub words: &'a mut Vec<u64>,
}
