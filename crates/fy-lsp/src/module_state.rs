use super::*;

pub(crate) enum ModuleState {
  Failed,
  Loaded(ModuleFile),
}
