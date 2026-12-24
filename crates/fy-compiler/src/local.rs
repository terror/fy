use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Local {
  pub end: Address,
  pub name: NameId,
  pub slot: Slot,
  pub start: Address,
}
