use super::*;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum Plain {
  Boolean(bool),
  Float(u64),
  Integer(i64),
  List(Vec<Self>),
  Map(Vec<(Self, Self)>),
  Nil,
  String(String),
  Symbol(String),
}

impl Plain {
  const MAX_DEPTH: usize = 32;

  pub(crate) fn literal(&self, vm: &mut Vm) -> Literal {
    match self {
      Self::Boolean(value) => Literal::Boolean(*value),
      Self::Float(bits) => Literal::Float(f64::from_bits(*bits)),
      Self::Integer(value) => Literal::Integer(*value),
      Self::List(items) => {
        Literal::List(items.iter().map(|item| item.literal(vm)).collect())
      }
      Self::Map(entries) => Literal::Map(
        entries
          .iter()
          .map(|(key, value)| (key.literal(vm), value.literal(vm)))
          .collect(),
      ),
      Self::Nil => Literal::Nil,
      Self::String(text) => Literal::String(text.clone()),
      Self::Symbol(name) => Literal::Symbol(vm.intern(name)),
    }
  }

  fn nested(vm: &Vm, value: Value, depth: usize) -> Result<Self> {
    ensure! {
      depth < Self::MAX_DEPTH,
      error::Unrecordable { what: "deeply nested data" },
    }

    let nested = |value| Self::nested(vm, value, depth + 1);

    Ok(match value.unpack() {
      Unpacked::Boolean(value) => Self::Boolean(value),
      Unpacked::EmptyList => Self::List(Vec::new()),
      Unpacked::Float(value) => Self::Float(value.to_bits()),
      Unpacked::Integer(value) => Self::Integer(value),
      Unpacked::Nil => Self::Nil,
      Unpacked::Object(address) => match vm.heap.get(address) {
        Object::Integer(value) => Self::Integer(value),
        Object::Map(_) | Object::Trie { .. } => Self::Map(
          vm.map_entries(value)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[key, value]| Ok((nested(*key)?, nested(*value)?)))
            .collect::<Result<Vec<(Self, Self)>>>()?,
        ),
        Object::Pair { .. } => {
          let mut items = Vec::new();

          let mut list = address;

          while let Object::Pair { first, rest } = vm.heap.get(list) {
            items.push(nested(first)?);

            let Some(address) = rest.as_object() else {
              break;
            };

            list = address;
          }

          Self::List(items)
        }
        Object::String(text) => Self::String(text.into()),
        Object::Cell(_)
        | Object::Closure { .. }
        | Object::Entry { .. }
        | Object::Instance { .. }
        | Object::Node { .. }
        | Object::Place { .. } => return Err(Self::unrecordable(vm, value)),
      },
      Unpacked::Symbol(name) => Self::Symbol(vm.name(name).into()),
      Unpacked::Accessor(_)
      | Unpacked::Function(_)
      | Unpacked::Slot(_)
      | Unpacked::Structure(_)
      | Unpacked::Undefined => return Err(Self::unrecordable(vm, value)),
    })
  }

  pub(crate) fn new(vm: &Vm, value: Value) -> Result<Self> {
    Self::nested(vm, value, 0)
  }

  fn unrecordable(vm: &Vm, value: Value) -> Error {
    error::Unrecordable {
      what: format!("a {}", vm.kind(value)),
    }
    .build()
  }
}
