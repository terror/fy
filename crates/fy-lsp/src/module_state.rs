use super::*;

pub(crate) enum ModuleState {
  Failed(String),
  Loaded(ModuleFile),
  Loading,
}
