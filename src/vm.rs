use super::*;

pub struct Vm {
  pub(crate) heap: Heap,
  pub(crate) id: u64,
  pub(crate) persistent: Vec<Weak<Cell<Value>>>,
  pub(crate) roots: Vec<Value>,
  stress: bool,
}

impl Default for Vm {
  fn default() -> Self {
    Self::new()
  }
}

impl Vm {
  pub fn new() -> Self {
    Self::with_config(Config::default())
  }

  pub(crate) fn reserve(&mut self, words: usize) {
    if !self.stress && !self.heap.is_full(words) {
      return;
    }

    let cells = self
      .persistent
      .iter()
      .filter_map(Weak::upgrade)
      .collect::<Vec<Rc<Cell<Value>>>>();

    let mut values =
      cells.iter().map(|cell| cell.get()).collect::<Vec<Value>>();

    self
      .heap
      .collect(self.roots.iter_mut().chain(&mut values), words);

    for (cell, value) in cells.iter().zip(values) {
      cell.set(value);
    }

    self.persistent = cells.iter().map(Rc::downgrade).collect();
  }

  pub fn scope<'env, T>(
    &mut self,
    f: impl for<'scope> FnOnce(&mut Scope<'scope, 'env>) -> T,
  ) -> T {
    f(&mut Scope {
      environment: PhantomData,
      roots: self.roots.len(),
      vm: self,
    })
  }

  #[cfg(test)]
  pub(crate) fn stress() -> Self {
    Self::with_config(Config { stress: true })
  }

  pub fn with_config(config: Config) -> Self {
    static ID: AtomicU64 = AtomicU64::new(0);

    let Config { stress } = config;

    Self {
      heap: Heap::new(),
      id: ID.fetch_add(1, atomic::Ordering::Relaxed),
      persistent: Vec::new(),
      roots: Vec::new(),
      stress,
    }
  }
}
