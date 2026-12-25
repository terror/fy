use super::*;

#[derive(Default)]
pub(crate) struct TestEnvironment {
  globals: usize,
  names: Table<NameId, String>,
  origins: Vec<Origin>,
  prototypes: usize,
  structures: Table<StructureId, Structure>,
}

impl TestEnvironment {
  #[track_caller]
  pub(crate) fn case(lint: &str, source: &str, expected: &[(&str, &str)]) {
    let warnings = Self::warnings(source)
      .into_iter()
      .filter(|warning| warning.lint == lint)
      .map(|warning| (warning.span.text(source), warning.message))
      .collect::<Vec<(&str, String)>>();

    let expected = expected
      .iter()
      .map(|(text, message)| (*text, message.to_string()))
      .collect::<Vec<(&str, String)>>();

    assert_eq!(warnings, expected, "{source}");
  }

  pub(crate) fn warnings(source: &str) -> Vec<Warning> {
    let module = fy_syntax::parse("foo", source).unwrap();

    analyze(&module, Origin::Main, &mut Self::default()).warnings
  }
}

impl Environment for TestEnvironment {
  type Error = ();

  fn add_structure(&mut self, structure: Structure) -> StructureId {
    self.structures.push(structure)
  }

  fn constant(&mut self, _literal: &Literal) -> ConstantId {
    ConstantId::new(0)
  }

  fn global(&mut self, _name: &str) -> GlobalId {
    self.globals += 1;
    GlobalId::new(self.globals - 1)
  }

  fn host(&mut self, name: &str) -> GlobalId {
    self.global(name)
  }

  fn import(&mut self, module: &str) -> Result<Namespace, ()> {
    if module == "missing" {
      return Err(());
    }

    let name = Name::from("bar");
    let mut namespace = Namespace::default();

    namespace.bindings.insert(
      name.clone(),
      Binding::Global {
        assignable: false,
        index: GlobalId::new(0),
      },
    );

    namespace.exports.insert(name);

    Ok(namespace)
  }

  fn intern(&mut self, name: &str) -> NameId {
    self
      .names
      .position(|n| n == name)
      .unwrap_or_else(|| self.names.push(name.into()))
  }

  fn is_builtin(&self, name: &str) -> bool {
    matches!(name, "+" | "print" | "raise")
  }

  fn is_defined(&self, _global: GlobalId) -> bool {
    false
  }

  fn known(&self) -> Vec<String> {
    vec!["+".into(), "app".into()]
  }

  fn mark(&mut self, origin: &Origin) -> Mark {
    self.origins.push(origin.clone());
    Mark(u32::try_from(self.origins.len() - 1).unwrap())
  }

  fn name(&self, name: NameId) -> &str {
    &self.names[name]
  }

  fn namespace(&self, _module: &str) -> Option<&Namespace> {
    None
  }

  fn origin(&self, mark: Mark) -> &Origin {
    &self.origins[mark.0 as usize]
  }

  fn prototype(&mut self, _prototype: Prototype) -> PrototypeId {
    self.prototypes += 1;
    PrototypeId::new(self.prototypes - 1)
  }

  fn resolve(&self, name: &str) -> Option<Binding> {
    match name {
      "+" | "print" | "raise" => Some(Binding::Global {
        assignable: false,
        index: GlobalId::new(0),
      }),
      "app" => Some(Binding::Host),
      _ => None,
    }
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
