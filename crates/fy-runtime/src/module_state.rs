use super::*;

pub(crate) enum ModuleState {
  Loaded(Namespace),
  Loading,
}
