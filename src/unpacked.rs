#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Unpacked {
  Boolean(bool),
  EmptyList,
  Float(f64),
  Function(usize),
  Integer(i64),
  Nil,
  Object(u64),
  Slot(usize),
}
