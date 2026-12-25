use super::*;

#[derive(Default)]
pub(crate) struct Frame {
  parent: Option<Rc<Self>>,
  variables: RefCell<BTreeMap<String, Value>>,
}

impl Frame {
  pub(crate) fn assign(&self, name: &str, value: Value) {
    if let Some(variable) = self.variables.borrow_mut().get_mut(name) {
      *variable = value;
      return;
    }

    self.parent.as_ref().unwrap().assign(name, value);
  }

  pub(crate) fn child(parent: &Rc<Self>) -> Rc<Self> {
    Rc::new(Self {
      parent: Some(parent.clone()),
      variables: RefCell::default(),
    })
  }

  pub(crate) fn clear(&self) {
    drop(self.variables.take());

    if let Some(parent) = &self.parent {
      parent.clear();
    }
  }

  pub(crate) fn define(&self, name: &str, value: Value) {
    self.variables.borrow_mut().insert(name.into(), value);
  }

  pub(crate) fn get(&self, name: &str) -> Option<Value> {
    self
      .variables
      .borrow()
      .get(name)
      .cloned()
      .or_else(|| self.parent.as_ref().and_then(|parent| parent.get(name)))
  }
}

impl Debug for Frame {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    f.debug_struct("Frame").finish_non_exhaustive()
  }
}
