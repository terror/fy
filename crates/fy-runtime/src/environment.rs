use super::*;

impl Vm {
  pub(crate) fn namespace_of(
    &mut self,
    origin: &Origin,
  ) -> Result<&mut Namespace> {
    match origin {
      Origin::Main => Ok(&mut self.main),
      Origin::Module(module) => match self.modules.get_mut(module) {
        Some(ModuleState::Loaded(namespace)) => Ok(namespace),
        Some(ModuleState::Loading) | None => {
          Err(error::UndefinedModule { module }.build())
        }
      },
      Origin::Prelude => unreachable!("the prelude is never evaluated again"),
    }
  }
}

impl Environment for Vm {
  type Error = Error;

  fn add_structure(&mut self, structure: Structure) -> StructureId {
    self.structures.push(structure)
  }

  fn constant(&mut self, literal: &Literal) -> ConstantId {
    let value = self.literal(literal);

    if !matches!(value.unpack(), Unpacked::Object(_))
      && let Some(index) =
        self.constants.position(|constant| *constant == value)
    {
      return index;
    }

    self.constants.push(value)
  }

  fn global(&mut self, name: &str) -> GlobalId {
    let name = self.intern(name);

    self.global_names.push(name);
    self.globals.push(Value::UNDEFINED)
  }

  fn host(&mut self, name: &str) -> GlobalId {
    let slot = Value::slot(self.intern(name));

    let index = self.global(name);

    self.globals[index] = slot;

    index
  }

  fn import(&mut self, module: &str) -> Result<Namespace> {
    match self.modules.get(module) {
      Some(ModuleState::Loaded(namespace)) => return Ok(namespace.clone()),
      Some(ModuleState::Loading) => {
        return Err(error::ImportCycle { module }.build());
      }
      None => {}
    }

    let loader = self
      .loader
      .clone()
      .context(error::UndefinedModule { module })?;

    let source = loader(module)?;

    self.modules.insert(module.into(), ModuleState::Loading);

    let result = self
      .compile(
        &format!("{module}.fy"),
        &source,
        Namespace::default(),
        Origin::Module(module.into()),
        &[],
      )
      .and_then(
        |Program {
           namespace,
           prototype,
         }| {
          self.execute(prototype, &[])?;
          self.roots.pop();
          Ok(namespace)
        },
      );

    match result {
      Ok(namespace) => {
        self
          .modules
          .insert(module.into(), ModuleState::Loaded(namespace.clone()));

        Ok(namespace)
      }
      Err(error) => {
        self.modules.remove(module);
        Err(error)
      }
    }
  }

  fn intern(&mut self, name: &str) -> NameId {
    if let Some(index) = self.names.get_index_of(name) {
      return NameId::new(index);
    }

    self.interned += name.len() / size_of::<u64>() + 1;

    NameId::new(self.names.insert_full(name.into()).0)
  }

  fn is_builtin(&self, name: &str) -> bool {
    !self.host.contains_key(name) && self.builtins.contains_key(name)
  }

  fn is_defined(&self, global: GlobalId) -> bool {
    self.globals[global] != Value::UNDEFINED
  }

  fn known(&self) -> Vec<String> {
    self
      .builtins
      .keys()
      .chain(self.host.keys())
      .cloned()
      .collect()
  }

  fn mark(&mut self, origin: &Origin) -> Mark {
    let mark = Mark(self.origins.len().try_into().unwrap());

    self.origins.push(origin.clone());

    mark
  }

  fn name(&self, name: NameId) -> &str {
    &self.names[name.index()]
  }

  fn namespace(&self, module: &str) -> Option<&Namespace> {
    match self.modules.get(module)? {
      ModuleState::Loaded(namespace) => Some(namespace),
      ModuleState::Loading => None,
    }
  }

  fn origin(&self, mark: Mark) -> &Origin {
    &self.origins[mark.0 as usize]
  }

  fn prototype(&mut self, prototype: Prototype) -> PrototypeId {
    self.prototypes.push(Rc::new(prototype))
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

  fn set_constructor(
    &mut self,
    structure: StructureId,
    prototype: PrototypeId,
  ) {
    self.structures[structure].constructor = Some(prototype);
  }

  fn structure(&self, structure: StructureId) -> &Structure {
    &self.structures[structure]
  }
}
