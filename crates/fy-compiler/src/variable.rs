use super::*;

#[derive(Debug)]
pub(crate) struct Variable {
  pub(crate) assigned: Cell<bool>,
  pub(crate) captured: Cell<bool>,
  pub(crate) defined: Cell<bool>,
  pub(crate) early: Cell<bool>,
  pub(crate) function: usize,
  pub(crate) hoisted: bool,
  pub(crate) name: usize,
  pub(crate) slot: Cell<usize>,
  pub(crate) symbol: Cell<Option<usize>>,
  pub(crate) uses: Cell<usize>,
}

impl Variable {
  pub(crate) fn is_boxed(&self) -> bool {
    self.captured.get() && (self.assigned.get() || self.early.get())
  }

  pub(crate) fn new(name: usize, function: usize, hoisted: bool) -> Rc<Self> {
    Rc::new(Self {
      assigned: Cell::new(false),
      captured: Cell::new(false),
      defined: Cell::new(!hoisted),
      early: Cell::new(false),
      function,
      hoisted,
      name,
      slot: Cell::new(0),
      symbol: Cell::new(None),
      uses: Cell::new(0),
    })
  }
}
