use super::*;

pub trait Monitor {
  fn pause(&self, scope: &mut Scope, error: &Error, calls: &[Call]) -> Restart;

  fn poll(&self, scope: &mut Scope);

  fn stop(&self, _scope: &mut Scope, _calls: &[Call]) {}
}
