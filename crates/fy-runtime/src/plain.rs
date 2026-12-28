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
  const MAX_SIZE: usize = 1 << 20;

  fn host(vm: &Vm, value: Value) -> Result<Self> {
    let mut path = Vec::new();

    let mut current = value;

    loop {
      match current.unpack() {
        Unpacked::Object(address)
          if let Object::Place { name, parent } =
            vm.store.heap.get(address) =>
        {
          path.push(vm.store.name(name).into());
          current = parent;
        }
        Unpacked::Slot(name) => {
          path.push(vm.store.name(name).into());
          path.reverse();
          return Ok(Self::Host(path));
        }
        _ => return Err(Self::unrecordable(vm, value)),
      }
    }
  }

  fn nested(
    vm: &Vm,
    value: Value,
    depth: usize,
    size: &Cell<usize>,
  ) -> Result<Self> {
    ensure! {
      depth < Self::MAX_DEPTH,
      error::Unrecordable { what: "deeply nested data" },
    }

    size.update(|size| size + 1);

    ensure! {
      size.get() <= Self::MAX_SIZE,
      error::Unrecordable { what: "very large data" },
    }

    vm.store.meter.work(1)?;

    let nested = |value| Self::nested(vm, value, depth + 1, size);

    Ok(match value.unpack() {
      Unpacked::Boolean(value) => Self::Boolean(value),
      Unpacked::EmptyList => Self::List(Vec::new()),
      Unpacked::Float(value) => Self::Float(value.to_bits()),
      Unpacked::Integer(value) => Self::Integer(value),
      Unpacked::Nil => Self::Nil,
      Unpacked::Object(address) => match vm.store.heap.get(address) {
        Object::Integer(value) => Self::Integer(value),
        Object::Map(_) | Object::Trie { .. } => Self::Map(
          vm.store
            .map_entries(value)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|[key, value]| Ok((nested(*key)?, nested(*value)?)))
            .collect::<Result<Vec<(Self, Self)>>>()?,
        ),
        Object::Pair { .. } => {
          let mut items = Vec::new();

          let mut list = address;

          while let Object::Pair { first, rest } = vm.store.heap.get(list) {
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
      Unpacked::Symbol(name) => Self::Symbol(vm.store.name(name).into()),
      Unpacked::Accessor(_)
      | Unpacked::Function(_)
      | Unpacked::Structure(_)
      | Unpacked::Undefined => return Err(Self::unrecordable(vm, value)),
    })
  }

  pub(crate) fn new(vm: &Vm, value: Value) -> Result<Self> {
    vm.store
      .meter
      .unmetered(|| Self::nested(vm, value, 0, &Cell::default()))
  }

  fn unrecordable(vm: &Vm, value: Value) -> Error {
    error::Unrecordable {
      what: format!("a {}", vm.store.kind(value)),
    }
    .build()
  }

  pub(crate) fn value(&self, vm: &mut Vm) -> Result<Value> {
    Ok(match self {
      Self::Boolean(value) => Value::boolean(*value),
      Self::Float(bits) => Value::float(f64::from_bits(*bits)),
      Self::Host(path) => {
        let (slot, path) = path.split_first().unwrap();

        let slot = Value::slot(vm.store.intern(slot));

        path.iter().fold(slot, |parent, name| {
          let name = vm.store.intern(name);

          vm.store.roots.push(parent);
          vm.store.collect(Header::Place.size());

          let parent = vm.store.roots.pop().unwrap();

          vm.store.heap.allocate(Object::Place { name, parent })
        })
      }
      Self::Integer(value) => vm.store.integer(*value),
      Self::List(items) => {
        let values = Self::values(items, Header::Pair.size(), vm)?;

        vm.store.list(&values)
      }
      Self::Map(entries) => {
        let items = entries
          .iter()
          .flat_map(|(key, value)| [key, value])
          .collect::<Vec<&Self>>();

        let values = Self::values(items, 2, vm)?;

        vm.store.allocate_map(&values)?
      }
      Self::Nil => Value::NIL,
      Self::String(text) => vm.store.string(text),
      Self::Symbol(name) => Value::symbol(vm.store.intern(name)),
    })
  }

  fn values<'a>(
    items: impl IntoIterator<Item = &'a Self>,
    words: usize,
    vm: &mut Vm,
  ) -> Result<Vec<Value>> {
    let start = vm.store.roots.len();

    for item in items {
      let value = item.value(vm)?;

      vm.store.roots.push(value);
    }

    vm.store.collect(1 + words * (vm.store.roots.len() - start));

    Ok(vm.store.roots.split_off(start))
  }
}
