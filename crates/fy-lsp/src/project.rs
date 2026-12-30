use super::*;

pub(crate) struct Project<'a> {
  folder: Option<PathBuf>,
  globals: usize,
  modules: BTreeMap<String, ModuleState>,
  names: Table<NameId, String>,
  natives: BTreeSet<String>,
  origins: Vec<Origin>,
  structures: Table<StructureId, Structure>,
  workspace: &'a Workspace,
}

impl<'a> Project<'a> {
  pub(crate) fn into_modules(self) -> BTreeMap<String, ModuleFile> {
    self
      .modules
      .into_iter()
      .filter_map(|(name, module)| match module {
        ModuleState::Failed(_) | ModuleState::Loading => None,
        ModuleState::Loaded(file) => Some((name, file)),
      })
      .collect()
  }

  fn load(&mut self, module: &str) -> Result<ModuleFile, String> {
    let library = fy_std::all(Vec::new())
      .into_iter()
      .find(|package| package.name() == module);

    let (natives, path, source) = match library {
      None => {
        let (path, source) = self.read(module)?;

        (BTreeSet::new(), Some(path), source)
      }
      Some(package) => (
        package.functions().map(Into::into).collect(),
        None,
        package.source().into(),
      ),
    };

    let data = Parse::new(&source)
      .module()
      .ok_or_else(|| format!("module `{module}` has errors"))?;

    let outer = mem::replace(&mut self.natives, natives);

    let Analysis {
      failures,
      index,
      mut namespace,
      ..
    } = fy_compiler::analyze(&data, Origin::Module(module.into()), self);

    let natives = mem::replace(&mut self.natives, outer);

    namespace.bindings.extend(natives.iter().map(|name| {
      let binding = Binding::Global {
        assignable: false,
        index: GlobalId::FIRST,
      };

      (name.as_str().into(), binding)
    }));

    Ok(ModuleFile {
      failure: failures.into_iter().next().map(|(_, failure)| failure),
      index,
      namespace,
      path,
      source,
    })
  }

  pub(crate) fn new(
    workspace: &'a Workspace,
    path: Option<&Path>,
    module: &Module,
  ) -> Self {
    Self {
      folder: path.and_then(|path| workspace.folder(path, module)),
      globals: 0,
      modules: BTreeMap::new(),
      names: iter::once("message".into()).collect(),
      natives: BTreeSet::new(),
      origins: Vec::new(),
      structures: iter::once(Structure {
        constructor: None,
        fields: iter::once(NameId::FIRST).collect(),
        name: "Error".into(),
        positional: 1,
      })
      .collect(),
      workspace,
    }
  }

  fn read(&self, module: &str) -> Result<(PathBuf, String), String> {
    let missing = || format!("module `{module}` was not found");

    let path = self
      .folder
      .as_ref()
      .and_then(|folder| self.workspace.module(folder, module))
      .ok_or_else(missing)?;

    let source =
      self
        .workspace
        .read(&path)
        .map_err(|error| match error.kind() {
          io::ErrorKind::NotFound => missing(),
          _ => format!("module `{module}` can't be read: {error}"),
        })?;

    Ok((path, source))
  }
}

impl Environment for Project<'_> {
  type Error = String;

  fn add_structure(&mut self, structure: Structure) -> StructureId {
    self.structures.push(structure)
  }

  fn constant(&mut self, _literal: &Literal) -> ConstantId {
    ConstantId::FIRST
  }

  fn global(&mut self, _name: &str) -> GlobalId {
    self.globals += 1;
    GlobalId::new(self.globals - 1)
  }

  fn host(&mut self, name: &str) -> GlobalId {
    self.global(name)
  }

  fn import(&mut self, module: &str) -> Result<Namespace, String> {
    if !self.modules.contains_key(module) {
      self.modules.insert(module.into(), ModuleState::Loading);

      let state = self
        .load(module)
        .map_or_else(ModuleState::Failed, ModuleState::Loaded);

      self.modules.insert(module.into(), state);
    }

    match &self.modules[module] {
      ModuleState::Failed(failure)
      | ModuleState::Loaded(ModuleFile {
        failure: Some(failure),
        ..
      }) => Err(failure.clone()),
      ModuleState::Loaded(file) => Ok(file.namespace.clone()),
      ModuleState::Loading => Err(format!("`{module}` imports itself")),
    }
  }

  fn intern(&mut self, name: &str) -> NameId {
    self
      .names
      .position(|other| other == name)
      .unwrap_or_else(|| self.names.push(name.into()))
  }

  fn is_builtin(&self, name: &str) -> bool {
    Builtin::from_name(name).is_some()
  }

  fn is_defined(&self, _global: GlobalId) -> bool {
    false
  }

  fn known(&self) -> Vec<String> {
    Builtin::ALL
      .iter()
      .map(|builtin| builtin.name.into())
      .collect()
  }

  fn mark(&mut self, origin: &Origin) -> Mark {
    let mark = Mark(self.origins.len().try_into().unwrap());

    self.origins.push(origin.clone());

    mark
  }

  fn name(&self, name: NameId) -> &str {
    &self.names[name]
  }

  fn namespace(&self, module: &str) -> Option<&Namespace> {
    match self.modules.get(module)? {
      ModuleState::Failed(_) | ModuleState::Loading => None,
      ModuleState::Loaded(file) => Some(&file.namespace),
    }
  }

  fn origin(&self, mark: Mark) -> &Origin {
    &self.origins[mark.0 as usize]
  }

  fn prototype(&mut self, _prototype: Prototype) -> PrototypeId {
    PrototypeId::FIRST
  }

  fn resolve(&self, name: &str) -> Option<Binding> {
    if name == "Error" {
      return Some(Binding::Structure(StructureId::FIRST));
    }

    let is_known = self.natives.contains(name) || self.is_builtin(name);

    is_known.then_some(Binding::Global {
      assignable: false,
      index: GlobalId::FIRST,
    })
  }

  fn set_constructor(
    &mut self,
    _structure: StructureId,
    _prototype: PrototypeId,
  ) {
  }

  fn structures(&self) -> &Table<StructureId, Structure> {
    &self.structures
  }
}
