use super::*;

#[derive(Clone, Copy)]
pub(crate) struct Source<'a> {
  pub(crate) constants: &'a [u64],
  pub(crate) heights: &'a BTreeMap<Address, usize>,
  pub(crate) id: PrototypeId,
  pub(crate) prototypes: &'a Table<PrototypeId, Rc<Prototype>>,
}
