use super::*;

impl Environment for Vm {
  type Error = Error;

  fn add_structure(&mut self, structure: Structure) -> usize {
    self.structures.push(structure);
    self.structures.len() - 1
  }

  fn constant(&mut self, literal: &Literal) -> usize {
    let value = self.literal(literal);

    if !matches!(value.unpack(), Unpacked::Object(_))
      && let Some(index) = self
        .constants
        .iter()
        .position(|constant| *constant == value)
    {
      return index;
    }

    self.constants.push(value);

    self.constants.len() - 1
  }

  fn global(&mut self, name: &str) -> usize {
    let name = self.intern(name);

    self.global_names.push(name);
    self.globals.push(Value::UNDEFINED);

    self.globals.len() - 1
  }

  fn host(&mut self, name: &str) -> usize {
    let slot = Value::slot(self.intern(name));

    let index = self.global(name);

    self.globals[index] = slot;

    index
  }

  fn import(&mut self, module: &str) -> Result<Namespace> {
    match self.modules.get(module) {
      Some(Some(namespace)) => return Ok(namespace.clone()),
      Some(None) => return Err(error::ImportCycle { module }.build()),
      None => {}
    }

    let loader = self
      .loader
      .clone()
      .context(error::UndefinedModule { module })?;

    let source = loader(module)?;

    self.modules.insert(module.into(), None);

    let result = self
      .compile(
        &format!("{module}.fy"),
        &source,
        Namespace::default(),
        false,
      )
      .and_then(
        |Program {
           namespace,
           prototype,
         }| {
          self.execute(prototype)?;
          self.roots.pop();
          Ok(namespace)
        },
      );

    match result {
      Ok(namespace) => {
        self.modules.insert(module.into(), Some(namespace.clone()));

        Ok(namespace)
      }
      Err(error) => {
        self.modules.remove(module);
        Err(error)
      }
    }
  }

  fn intern(&mut self, name: &str) -> usize {
    if let Some(index) = self.names.get_index_of(name) {
      return index;
    }

    self.names.insert_full(name.into()).0
  }

  fn is_builtin(&self, name: &str) -> bool {
    !self.host.contains_key(name) && self.builtins.contains_key(name)
  }

  fn is_defined(&self, global: usize) -> bool {
    self.globals[global] != Value::UNDEFINED
  }

  fn name(&self, name: usize) -> &str {
    &self.names[name]
  }

  fn prototype(&mut self, prototype: Prototype) -> usize {
    self.prototypes.push(Rc::new(prototype));
    self.prototypes.len() - 1
  }

  fn resolve(&self, name: &str) -> Option<Binding> {
    if let Some(index) = self.host.get(name) {
      return Some(match self.globals[*index].unpack() {
        Unpacked::Slot(_) => Binding::Host,
        _ => Binding::Global {
          assignable: false,
          index: *index,
        },
      });
    }

    self.builtins.get(name).cloned()
  }

  fn set_constructor(&mut self, structure: usize, prototype: usize) {
    self.structures[structure].constructor = prototype;
  }

  fn structure(&self, structure: usize) -> &Structure {
    &self.structures[structure]
  }
}
