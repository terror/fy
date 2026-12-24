use super::*;

#[derive(Clone, Copy, Debug)]
pub struct Handle<'scope> {
  pub(crate) index: usize,
  pub(crate) marker: PhantomData<&'scope ()>,
  pub(crate) vm: u64,
}
