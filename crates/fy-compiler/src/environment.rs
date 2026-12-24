use super::*;

pub trait Environment {
  type Error;

  fn add_structure(&mut self, structure: Structure) -> StructureId;

  fn constant(&mut self, literal: &Literal) -> ConstantId;

  fn global(&mut self, name: &str) -> GlobalId;

  fn host(&mut self, name: &str) -> GlobalId;

  fn import(&mut self, module: &str) -> Result<Namespace, Self::Error>;

  fn intern(&mut self, name: &str) -> NameId;

  fn is_builtin(&self, name: &str) -> bool;

  fn is_defined(&self, global: GlobalId) -> bool;

  fn known(&self) -> Vec<String>;

  fn mark(&mut self, origin: &Origin) -> Mark;

  fn name(&self, name: NameId) -> &str;

  fn namespace(&self, module: &str) -> Option<&Namespace>;

  fn origin(&self, mark: Mark) -> &Origin;

  fn prototype(&mut self, prototype: Prototype) -> PrototypeId;

  fn resolve(&self, name: &str) -> Option<Binding>;

  fn set_constructor(&mut self, structure: StructureId, prototype: PrototypeId);

  fn structure(&self, structure: StructureId) -> &Structure;
}
