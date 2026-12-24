use super::*;

pub(crate) struct Project<'a> {
  documents: &'a BTreeMap<String, Document>,
  folder: Option<PathBuf>,
  globals: usize,
  modules: BTreeMap<String, Option<ModuleFile>>,
  names: Vec<String>,
  structures: Vec<Structure>,
}

impl<'a> Project<'a> {
  pub(crate) fn into_modules(self) -> BTreeMap<String, ModuleFile> {
    self
      .modules
      .into_iter()
      .filter_map(|(name, module)| Some((name, module?)))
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
      names: vec!["message".into()],
      structures: vec![Structure {
        constructor: 0,
        fields: vec![0],
        name: "Error".into(),
        positional: 1,
      }],
    }
  }
}

impl Environment for Project<'_> {
  type Error = String;

  fn add_structure(&mut self, structure: Structure) -> usize {
    self.structures.push(structure);
    self.structures.len() - 1
  }

  fn constant(&mut self, _literal: &Literal) -> usize {
    0
  }

  fn global(&mut self, _name: &str) -> usize {
    self.globals += 1;
    self.globals - 1
  }

  fn host(&mut self, name: &str) -> usize {
    self.global(name)
  }

  fn import(&mut self, module: &str) -> Result<Namespace, String> {
    match self.modules.get(module) {
      Some(Some(file)) => return Ok(file.namespace.clone()),
      Some(None) => return Err(format!("`{module}` can't be loaded")),
      None => {}
    }

    self.modules.insert(module.into(), None);

    let (path, source) = self
      .load(module)
      .ok_or_else(|| format!("module `{module}` not found"))?;

    let data = Parse::new(&source)
      .module()
      .ok_or_else(|| format!("module `{module}` has errors"))?;

    let Analysis {
      index, namespace, ..
    } = fy_compiler::analyze(&data, self);

    self.modules.insert(
      module.into(),
      Some(ModuleFile {
        index,
        namespace: namespace.clone(),
        path,
        source,
      }),
    );

    Ok(namespace)
  }

  fn intern(&mut self, name: &str) -> usize {
    self
      .names
      .iter()
      .position(|other| other == name)
      .unwrap_or_else(|| {
        self.names.push(name.into());
        self.names.len() - 1
      })
  }

  fn is_builtin(&self, name: &str) -> bool {
    Builtin::from_name(name).is_some()
  }

  fn is_defined(&self, _global: usize) -> bool {
    false
  }

  fn name(&self, name: usize) -> &str {
    &self.names[name]
  }

  fn prototype(&mut self, _prototype: Prototype) -> usize {
    0
  }

  fn resolve(&self, name: &str) -> Option<Binding> {
    if name == "Error" {
      return Some(Binding::Structure(0));
    }

    self.is_builtin(name).then_some(Binding::Global {
      assignable: false,
      index: 0,
    })
  }

  fn set_constructor(&mut self, _structure: usize, _prototype: usize) {}

  fn structure(&self, structure: usize) -> &Structure {
    &self.structures[structure]
  }
}
