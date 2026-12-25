use super::*;

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "kebab-case"))]
pub enum Plain {
  Boolean(bool),
  Float(u64),
  Host(Vec<String>),
  Integer(i64),
  List(Vec<Self>),
  Map(Vec<(Self, Self)>),
  Nil,
  String(String),
  Symbol(String),
}

impl Plain {
  const MAX_DEPTH: usize = 32;

  fn host(vm: &Vm, value: Value) -> Result<Self> {
    let mut path = Vec::new();

    let mut current = value;

    loop {
      match current.unpack() {
        Unpacked::Object(address)
          if let Object::Place { name, parent } = vm.heap.get(address) =>
        {
          path.push(vm.name(name).into());
          current = parent;
        }
        Unpacked::Slot(name) => {
          path.push(vm.name(name).into());
          path.reverse();
          return Ok(Self::Host(path));
        }
        _ => return Err(Self::unrecordable(vm, value)),
      }
    }
  }

  fn nested(vm: &Vm, value: Value, depth: usize) -> Result<Self> {
    ensure! {
      depth < Self::MAX_DEPTH,
      error::Unrecordable { what: "deeply nested data" },
    }

    vm.meter.work(1)?;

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
        | Object::Node { .. } => return Err(Self::unrecordable(vm, value)),
        Object::Place { .. } => Self::host(vm, value)?,
      },
      Unpacked::Slot(_) => Self::host(vm, value)?,
      Unpacked::Symbol(name) => Self::Symbol(vm.name(name).into()),
      Unpacked::Accessor(_)
      | Unpacked::Function(_)
      | Unpacked::Structure(_)
      | Unpacked::Undefined => return Err(Self::unrecordable(vm, value)),
    })
  }

  pub(crate) fn new(vm: &Vm, value: Value) -> Result<Self> {
    vm.meter.unmetered(|| Self::nested(vm, value, 0))
  }

  fn unrecordable(vm: &Vm, value: Value) -> Error {
    error::Unrecordable {
      what: format!("a {}", vm.kind(value)),
    }
    .build()
  }

  pub(crate) fn value(&self, vm: &mut Vm) -> Result<Value> {
    Ok(match self {
      Self::Boolean(value) => Value::boolean(*value),
      Self::Float(bits) => Value::float(f64::from_bits(*bits)),
      Self::Host(path) => {
        let (slot, path) = path.split_first().unwrap();

        let slot = Value::slot(vm.intern(slot));

        path.iter().fold(slot, |parent, name| {
          let name = vm.intern(name);

          vm.roots.push(parent);
          vm.collect(Header::Place.size());

          let parent = vm.roots.pop().unwrap();

          vm.heap.allocate(Object::Place { name, parent })
        })
      }
      Self::Integer(value) => vm.integer(*value),
      Self::List(items) => {
        let values = Self::values(items, Header::Pair.size(), vm)?;

        vm.list(&values)
      }
      Self::Map(entries) => {
        let items = entries
          .iter()
          .flat_map(|(key, value)| [key, value])
          .collect::<Vec<&Self>>();

        let values = Self::values(items, 2, vm)?;

        vm.allocate_map(&values)?
      }
      Self::Nil => Value::NIL,
      Self::String(text) => vm.string(text),
      Self::Symbol(name) => Value::symbol(vm.intern(name)),
    })
  }

  fn values<'a>(
    items: impl IntoIterator<Item = &'a Self>,
    words: usize,
    vm: &mut Vm,
  ) -> Result<Vec<Value>> {
    let start = vm.roots.len();

    for item in items {
      let value = item.value(vm)?;

      vm.roots.push(value);
    }

    vm.collect(1 + words * (vm.roots.len() - start));

    Ok(vm.roots.split_off(start))
  }
}
