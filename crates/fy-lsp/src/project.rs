use super::*;

pub(crate) struct Project<'a> {
  documents: &'a BTreeMap<String, Document>,
  folder: Option<PathBuf>,
  globals: usize,
  modules: BTreeMap<String, ModuleState>,
  names: Table<NameId, String>,
  origins: Vec<Origin>,
  structures: Table<StructureId, Structure>,
}

impl<'a> Project<'a> {
  pub(crate) fn into_modules(self) -> BTreeMap<String, ModuleFile> {
    self
      .modules
      .into_iter()
      .filter_map(|(name, module)| match module {
        ModuleState::Failed => None,
        ModuleState::Loaded(file) => Some((name, file)),
      })
      .collect()
  }

  fn load(&self, module: &str) -> Option<(PathBuf, String)> {
    self.folder.as_ref()?.ancestors().find_map(|folder| {
      let path = folder.join(format!("{module}.fy"));

      let source = self
        .documents
        .iter()
        .find(|(uri, _)| functions::path(uri).as_ref() == Some(&path))
        .map(|(_, document)| document.source().to_string())
        .or_else(|| fs::read_to_string(&path).ok())?;

      Some((path, source))
    })
  }

  pub(crate) fn new(
    documents: &'a BTreeMap<String, Document>,
    path: Option<&Path>,
  ) -> Self {
    Self {
      documents,
      folder: path.and_then(Path::parent).map(Path::to_path_buf),
      globals: 0,
      modules: BTreeMap::new(),
      names: iter::once("message".into()).collect(),
      origins: Vec::new(),
      structures: iter::once(Structure {
        constructor: None,
        fields: iter::once(NameId::FIRST).collect(),
        name: "Error".into(),
        positional: 1,
      })
      .collect(),
    }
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
    match self.modules.get(module) {
      Some(ModuleState::Loaded(file)) => return Ok(file.namespace.clone()),
      Some(ModuleState::Failed) => {
        return Err(format!("`{module}` can't be loaded"));
      }
      None => {}
    }

    self.modules.insert(module.into(), ModuleState::Failed);

    let (path, source) = self
      .load(module)
      .ok_or_else(|| format!("module `{module}` not found"))?;

    let data = Parse::new(&source)
      .module()
      .ok_or_else(|| format!("module `{module}` has errors"))?;

    let Analysis {
      index, namespace, ..
    } = fy_compiler::analyze(&data, Origin::Module(module.into()), self);

    self.modules.insert(
      module.into(),
      ModuleState::Loaded(ModuleFile {
        index,
        namespace: namespace.clone(),
        path,
        source,
      }),
    );

    Ok(namespace)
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
      ModuleState::Failed => None,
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

    self.is_builtin(name).then_some(Binding::Global {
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

  fn structure(&self, structure: StructureId) -> &Structure {
    &self.structures[structure]
  }
}
