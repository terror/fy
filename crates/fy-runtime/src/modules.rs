use super::*;

#[derive(Default)]
pub(crate) struct Modules {
  pub(crate) definitions: BTreeMap<GlobalId, (Rc<Script>, Definition)>,
  pub(crate) loader: Option<Loader>,
  pub(crate) main: Namespace,
  pub(crate) packages: BTreeMap<String, Package>,
  pub(crate) states: BTreeMap<String, ModuleState>,
}

impl Modules {
  pub(crate) fn namespace(
    &mut self,
    origin: &Origin,
  ) -> Result<&mut Namespace> {
    match origin {
      Origin::Main => Ok(&mut self.main),
      Origin::Module(module) => match self.states.get_mut(module) {
        Some(ModuleState::Loaded(namespace)) => Ok(namespace),
        Some(ModuleState::Loading) | None => {
          Err(error::UndefinedModule { module }.build())
        }
      },
      Origin::Prelude => unreachable!("the prelude is never evaluated again"),
    }
  }

  pub(crate) fn remember(&mut self, script: &Rc<Script>, program: &Program) {
    self
      .definitions
      .extend(program.definitions.iter().map(|definition| {
        (definition.index, (script.clone(), definition.clone()))
      }));
  }

  pub(crate) fn users(
    &self,
    changed: &[Rc<Transformer>],
    defined: &BTreeSet<GlobalId>,
  ) -> Vec<(Rc<Script>, Definition)> {
    self
      .definitions
      .iter()
      .filter(|(index, (_, definition))| {
        !defined.contains(index)
          && definition
            .transformers
            .iter()
            .any(|transformer| changed.contains(transformer))
      })
      .map(|(_, user)| user.clone())
      .collect::<Vec<(Rc<Script>, Definition)>>()
  }
}
