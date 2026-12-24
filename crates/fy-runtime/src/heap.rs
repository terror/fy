use super::*;

#[derive(Debug)]
pub(crate) struct Heap {
  base: u64,
  capacity: usize,
  stress: bool,
  words: Vec<u64>,
}

impl Heap {
  const INITIAL_CAPACITY: usize = 1 << 12;

  pub(crate) fn allocate(&mut self, object: Object) -> Value {
    let start = self.words.len();

    let address = self.base + u64::try_from(start).unwrap();

    let header = Header::from(object);

    self.words.push(header.encode());

    match object {
      Object::Cell(value) => self.words.push(value.bits()),
      Object::Closure {
        captures: values, ..
      }
      | Object::Instance { fields: values, .. }
      | Object::Map(values)
      | Object::Node {
        children: values, ..
      } => {
        self.words.extend_from_slice(bytemuck::cast_slice(values));
      }
      Object::Entry {
        key,
        sequence,
        value,
      } => self.words.extend([key.bits(), value.bits(), sequence]),
      Object::Integer(value) => self.words.push(value.cast_unsigned()),
      Object::Pair { first, rest } => {
        self.words.extend([first.bits(), rest.bits()]);
      }
      Object::Place { name, parent } => {
        self
          .words
          .extend([parent.bits(), u64::try_from(name.index()).unwrap()]);
      }
      Object::String(string) => {
        self.words.resize(start + header.size(), 0);

        bytemuck::cast_slice_mut::<u64, u8>(&mut self.words[start + 1..])
          [..string.len()]
          .copy_from_slice(string.as_bytes());
      }
      Object::Trie { length, next, root } => {
        self
          .words
          .extend([root.bits(), u64::try_from(length).unwrap(), next]);
      }
    }

    Value::object(address)
  }

  pub(crate) fn collect<'a>(
    &mut self,
    roots: impl IntoIterator<Item = &'a mut Value>,
    additional: usize,
  ) {
    let end = self.base + u64::try_from(self.words.len()).unwrap();

    let base = if end > Value::PAYLOAD_MAX / 2 { 0 } else { end };

    let mut target = Self {
      base,
      capacity: self.capacity,
      stress: self.stress,
      words: Vec::with_capacity(self.words.len()),
    };

    for root in roots {
      *root = self.forward(*root, &mut target);
    }

    let mut position = 0;

    while position < target.words.len() {
      let header = Header::decode(target.words[position]);

      for index in position + 1..=position + header.values() {
        let value = Value::from_bits(target.words[index]);

        target.words[index] = self.forward(value, &mut target).bits();
      }

      position += header.size();
    }

    target.capacity =
      Self::INITIAL_CAPACITY.max((target.words.len() + additional) * 2);

    *self = target;
  }

  fn forward(&mut self, value: Value, target: &mut Self) -> Value {
    let Unpacked::Object(address) = value.unpack() else {
      return value;
    };

    let start = self.index(address);

    let header = Header::decode(self.words[start]);

    if let Header::Forward(address) = header {
      return Value::object(address);
    }

    let address = target.base + u64::try_from(target.words.len()).unwrap();

    target
      .words
      .extend_from_slice(&self.words[start..start + header.size()]);

    self.words[start] = Header::Forward(address).encode();

    Value::object(address)
  }

  pub(crate) fn get(&self, address: u64) -> Object<'_> {
    let start = self.index(address);

    let header = Header::decode(self.words[start]);

    let body = &self.words[start + 1..start + header.size()];

    match header {
      Header::Cell => Object::Cell(Value::from_bits(body[0])),
      Header::Closure { prototype, .. } => Object::Closure {
        captures: bytemuck::cast_slice(body),
        prototype,
      },
      Header::Entry => Object::Entry {
        key: Value::from_bits(body[0]),
        sequence: body[2],
        value: Value::from_bits(body[1]),
      },
      Header::Forward(_) => {
        unreachable!("forwarded objects only exist during collection")
      }
      Header::Instance { structure, .. } => Object::Instance {
        fields: bytemuck::cast_slice(body),
        structure,
      },
      Header::Integer => Object::Integer(body[0].cast_signed()),
      Header::Map(_) => Object::Map(bytemuck::cast_slice(body)),
      Header::Node { bitmap, .. } => Object::Node {
        bitmap,
        children: bytemuck::cast_slice(body),
      },
      Header::Pair => Object::Pair {
        first: Value::from_bits(body[0]),
        rest: Value::from_bits(body[1]),
      },
      Header::Place => Object::Place {
        name: NameId::new(usize::try_from(body[1]).unwrap()),
        parent: Value::from_bits(body[0]),
      },
      Header::String(length) => Object::String(
        str::from_utf8(&bytemuck::cast_slice(body)[..length]).unwrap(),
      ),
      Header::Trie => Object::Trie {
        length: usize::try_from(body[1]).unwrap(),
        next: body[2],
        root: Value::from_bits(body[0]),
      },
    }
  }

  pub(crate) fn header(&self, address: u64) -> Header {
    Header::decode(self.words[self.index(address)])
  }

  fn index(&self, address: u64) -> usize {
    usize::try_from(address.checked_sub(self.base).expect("stale value"))
      .unwrap()
  }

  pub(crate) fn is_full(&self, additional: usize) -> bool {
    self.stress || self.words.len() + additional > self.capacity
  }

  pub(crate) fn new(stress: bool) -> Self {
    Self {
      base: 0,
      capacity: Self::INITIAL_CAPACITY,
      stress,
      words: Vec::new(),
    }
  }

  pub(crate) fn pair(&self, address: u64) -> Option<(Value, Value)> {
    let start = self.index(address);

    let [header, first, rest] = self.words.get(start..start + 3)? else {
      return None;
    };

    Header::is_pair(*header)
      .then(|| (Value::from_bits(*first), Value::from_bits(*rest)))
  }

  pub(crate) fn set_cell(&mut self, address: u64, value: Value) {
    let start = self.index(address);

    assert_eq!(Header::decode(self.words[start]), Header::Cell);

    self.words[start + 1] = value.bits();
  }

  pub(crate) fn shrink(&mut self) {
    self.capacity = self.words.len();
  }

  pub(crate) fn size(&self) -> usize {
    self.words.len()
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[track_caller]
  fn address(value: Value) -> u64 {
    match value.unpack() {
      Unpacked::Object(address) => address,
      unpacked => panic!("not an object: {unpacked:?}"),
    }
  }

  #[test]
  fn addresses_wrap() {
    let mut heap = Heap::new(false);

    heap.base = Value::PAYLOAD_MAX / 2;

    let mut root = heap.allocate(Object::String("foo"));

    heap.collect([&mut root], 0);

    assert_eq!(address(root), 0);
    assert_eq!(heap.get(0), Object::String("foo"));
  }

  #[test]
  fn capacity_fits_live_and_additional_words() {
    let mut heap = Heap::new(false);

    assert!(heap.is_full(Heap::INITIAL_CAPACITY + 1));

    heap.collect([], Heap::INITIAL_CAPACITY + 1);

    assert_eq!(heap.capacity, (Heap::INITIAL_CAPACITY + 1) * 2);
  }

  #[test]
  fn cells_and_aggregates_are_traced() {
    let mut heap = Heap::new(false);

    let string = heap.allocate(Object::String("foo"));

    let cell = heap.allocate(Object::Cell(Value::NIL));

    heap.set_cell(address(cell), string);

    let closure = heap.allocate(Object::Closure {
      captures: &[cell],
      prototype: PrototypeId::new(1),
    });

    let instance = heap.allocate(Object::Instance {
      fields: &[closure],
      structure: StructureId::new(2),
    });

    let mut root = heap.allocate(Object::Map(&[string, instance]));

    heap.collect([&mut root], 0);

    let Object::Map(&[string, instance]) = heap.get(address(root)) else {
      panic!("not a map");
    };

    let Object::Instance {
      fields: &[closure],
      structure,
    } = heap.get(address(instance))
    else {
      panic!("not an instance");
    };

    let Object::Closure {
      captures: &[cell],
      prototype,
    } = heap.get(address(closure))
    else {
      panic!("not a closure");
    };

    assert_eq!(structure, StructureId::new(2));
    assert_eq!(prototype, PrototypeId::new(1));
    assert_eq!(heap.get(address(cell)), Object::Cell(string));
    assert_eq!(heap.get(address(string)), Object::String("foo"));
  }

  #[test]
  fn garbage_is_dropped() {
    let mut heap = Heap::new(false);

    heap.allocate(Object::String("foo"));

    let mut root = heap.allocate(Object::Integer(i64::MAX));

    heap.collect([&mut root], 0);

    assert_eq!(heap.words.len(), 2);
    assert_eq!(heap.get(address(root)), Object::Integer(i64::MAX));
  }

  #[test]
  fn shared_objects_are_copied_once() {
    let mut heap = Heap::new(false);

    let string = heap.allocate(Object::String("foo bar baz"));

    let mut root = heap.allocate(Object::Pair {
      first: string,
      rest: string,
    });

    heap.collect([&mut root], 0);

    let Object::Pair { first, rest } = heap.get(address(root)) else {
      panic!("not a pair");
    };

    assert_eq!(first, rest);
    assert_eq!(heap.get(address(first)), Object::String("foo bar baz"));
    assert_eq!(heap.words.len(), 6);
  }

  #[test]
  #[should_panic(expected = "stale value")]
  fn stale_values_are_detected() {
    let mut heap = Heap::new(false);

    let value = heap.allocate(Object::String("foo"));

    heap.collect([], 0);

    heap.get(address(value));
  }
}
