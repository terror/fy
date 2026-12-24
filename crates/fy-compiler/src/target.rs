use super::*;

#[derive(Clone, Copy, Debug)]
pub enum Target {
  Local(Short<Slot>),
  Stack,
}
