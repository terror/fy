use super::*;

type Scope = BTreeMap<Name, Rc<Variable>>;

#[derive(Default)]
pub(crate) struct Scopes {
  scopes: Vec<Scope>,
  visible: BTreeMap<Name, Vec<Rc<Variable>>>,
}

impl Scopes {
  pub(crate) fn get(&self, name: &Name) -> Option<&Rc<Variable>> {
    self.visible.get(name)?.last()
  }

  pub(crate) fn last(&self) -> &Scope {
    self.scopes.last().unwrap()
  }

  pub(crate) fn len(&self) -> usize {
    self.scopes.len()
  }

  pub(crate) fn names(&self) -> impl Iterator<Item = &Name> {
    self.visible.keys()
  }

  pub(crate) fn push(&mut self, scope: Scope) {
    for (name, variable) in &scope {
      self
        .visible
        .entry(name.clone())
        .or_default()
        .push(variable.clone());
    }

    self.scopes.push(scope);
  }

  pub(crate) fn truncate(&mut self, len: usize) {
    for name in self.scopes.drain(len..).flat_map(Scope::into_keys) {
      let variables = self.visible.get_mut(&name).unwrap();

      variables.pop();

      if variables.is_empty() {
        self.visible.remove(&name);
      }
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn shadowing() {
    let foo = Name::from("foo");
    let bar = Name::from("bar");

    let variable = |slot| Variable::new(NameId::new(slot), 0, false);

    let mut scopes = Scopes::default();

    scopes.push([(foo.clone(), variable(0))].into());
    scopes
      .push([(foo.clone(), variable(1)), (bar.clone(), variable(2))].into());

    let mut case = |len, expected: Option<usize>, names: &[&Name]| {
      scopes.truncate(len);

      assert_eq!(
        scopes.get(&foo).map(|variable| variable.name),
        expected.map(NameId::new)
      );
      assert_eq!(scopes.names().collect::<Vec<&Name>>(), names);
      assert_eq!(scopes.len(), len);
    };

    case(2, Some(1), &[&bar, &foo]);
    case(1, Some(0), &[&foo]);
    case(0, None, &[]);
  }
}
