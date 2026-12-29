use super::*;

impl Environment for Vm {
  type Error = Error;

  fn add_structure(&mut self, structure: Structure) -> StructureId {
    self.store.structures.push(structure)
  }

  fn constant(&mut self, literal: &Literal) -> ConstantId {
    let value = self.store.literal(literal);

    if !matches!(value.unpack(), Unpacked::Object(_))
      && let Some(index) =
        self.store.constants.position(|constant| *constant == value)
    {
      return index;
    }

    self.store.constants.push(value)
  }

  fn global(&mut self, name: &str) -> GlobalId {
    let name = self.store.intern(name);

    self.global_names.push(name);
    self.store.globals.push(Value::UNDEFINED)
  }

  fn host(&mut self, name: &str) -> GlobalId {
    let slot = Value::slot(self.store.intern(name));

    let index = self.global(name);

    self.store.globals[index] = slot;

    index
  }

  fn import(&mut self, module: &str) -> Result<Namespace> {
    match self.modules.states.get(module) {
      Some(ModuleState::Loaded(namespace)) => return Ok(namespace.clone()),
      Some(ModuleState::Loading) => {
        return Err(error::ImportCycle { module }.build());
      }
      None => {}
    }

    let package = self.load(module)?;

    self
      .modules
      .states
      .insert(module.into(), ModuleState::Loading);

    let bindings = package
      .functions
      .iter()
      .map(|(name, native)| {
        let value = self.host_function(name, native.clone());

        let index = self.global(name);

        self.store.globals[index] = value;

        let binding = Binding::Global {
          assignable: false,
          index,
        };

        (name.as_str().into(), binding)
      })
      .collect();

    let result = self
      .compile(
        &format!("{module}.fy"),
        package.source(),
        Namespace {
          bindings,
          ..Namespace::default()
        },
        Origin::Module(module.into()),
        &[],
      )
      .and_then(|program| {
        let script = self.store.prototypes[program.prototype].script.clone();

        self.modules.remember(&script, &program);
        self.execute(program.prototype, &[])?;
        self.store.roots.pop();
        Ok(program.namespace)
      });

    match result {
      Ok(namespace) => {
        self
          .modules
          .states
          .insert(module.into(), ModuleState::Loaded(namespace.clone()));

        Ok(namespace)
      }
      Err(error) => {
        self.modules.states.remove(module);
        Err(error)
      }
    }
  }

  fn intern(&mut self, name: &str) -> NameId {
    self.store.intern(name)
  }

  fn is_builtin(&self, name: &str) -> bool {
    !self.host.contains_key(name) && self.builtins.contains_key(name)
  }

  fn is_defined(&self, global: GlobalId) -> bool {
    self.store.globals[global] != Value::UNDEFINED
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
    self.store.name(name)
  }

  fn namespace(&self, module: &str) -> Option<&Namespace> {
    match self.modules.states.get(module)? {
      ModuleState::Loaded(namespace) => Some(namespace),
      ModuleState::Loading => None,
    }
  }

  fn origin(&self, mark: Mark) -> &Origin {
    &self.origins[mark.0 as usize]
  }

  fn prototype(&mut self, prototype: Prototype) -> PrototypeId {
    self.store.prototypes.push(Rc::new(prototype))
  }

  fn resolve(&self, name: &str) -> Option<Binding> {
    if let Some(index) = self.host.get(name) {
      return Some(match self.store.globals[*index].unpack() {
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
    self.store.structures[structure].constructor = Some(prototype);
  }

  fn structures(&self) -> &Table<StructureId, Structure> {
    &self.store.structures
  }
}
