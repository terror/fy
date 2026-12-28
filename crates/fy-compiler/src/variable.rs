use super::*;

#[derive(Debug)]
pub struct Variable {
  pub(crate) assignable: Cell<bool>,
  pub(crate) assigned: Cell<bool>,
  pub(crate) captured: Cell<bool>,
  pub(crate) defined: Cell<bool>,
  pub(crate) early: Cell<bool>,
  pub(crate) function: usize,
  pub(crate) hoisted: bool,
  pub(crate) name: NameId,
  pub(crate) slot: Cell<Option<Slot>>,
  pub(crate) symbol: Cell<Option<SymbolId>>,
  pub(crate) uses: Cell<usize>,
}

impl Variable {
  pub(crate) fn is_boxed(&self) -> bool {
    self.captured.get() && (self.assigned.get() || self.early.get())
  }

  pub(crate) fn new(name: NameId, function: usize, hoisted: bool) -> Rc<Self> {
    Rc::new(Self {
      assignable: Cell::new(true),
      assigned: Cell::new(false),
      captured: Cell::new(false),
      defined: Cell::new(false),
      early: Cell::new(false),
      function,
      hoisted,
      name,
      slot: Cell::new(None),
      symbol: Cell::new(None),
      uses: Cell::new(0),
    })
  }

  pub(crate) fn slot(&self) -> Slot {
    self.slot.get().unwrap()
  }
}
