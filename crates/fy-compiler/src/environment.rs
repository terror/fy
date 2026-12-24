use super::*;

pub trait Environment {
  type Error;

  fn add_structure(&mut self, structure: Structure) -> usize;

  fn constant(&mut self, literal: &Literal) -> usize;

  fn global(&mut self, name: &str) -> usize;

  fn host(&mut self, name: &str) -> usize;

  fn import(&mut self, module: &str) -> Result<Namespace, Self::Error>;

  fn intern(&mut self, name: &str) -> usize;

  fn is_builtin(&self, name: &str) -> bool;

  fn is_defined(&self, global: usize) -> bool;

  fn name(&self, name: usize) -> &str;

  fn prototype(&mut self, prototype: Prototype) -> usize;

  fn resolve(&self, name: &str) -> Option<Binding>;

  fn set_constructor(&mut self, structure: usize, prototype: usize);

  fn structure(&self, structure: usize) -> &Structure;
}
