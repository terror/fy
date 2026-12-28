use super::*;

#[derive(Debug)]
pub(crate) struct Heap {
  base: u64,
  capacity: usize,
  collections: u64,
  limit: usize,
  live: usize,
  nursery: usize,
  old: usize,
  remembered: Vec<usize>,
  scratch: Vec<u64>,
  stress: bool,
  words: Vec<u64>,
}

impl Heap {
  const FIRST: u64 = Header::STALE + 1;
  const MIN_NURSERY: usize = 1 << 12;
  pub(crate) const NURSERY: usize = 1 << 15;

  fn address(&self, index: usize) -> u64 {
    self.base + u64::try_from(index).unwrap()
  }

  pub(crate) fn allocate(&mut self, object: Object) -> Value {
    let start = self.words.len();

    let address = self.address(start);

    let header = Header::from(object);

    if let Object::Pair { first, rest } = object {
      self
        .words
        .extend([header.encode(), first.bits(), rest.bits()]);

      return Value::object(address);
    }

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
        let (chunks, rest) = string.as_bytes().as_chunks::<8>();

        self
          .words
          .extend(chunks.iter().map(|chunk| u64::from_ne_bytes(*chunk)));

        if !rest.is_empty() {
          let mut last = [0; 8];

          last[..rest.len()].copy_from_slice(rest);

          self.words.push(u64::from_ne_bytes(last));
        }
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
    collection: Collection,
    roots: impl IntoIterator<Item = &'a mut Value>,
    additional: usize,
  ) {
    let end = self.words.len();

    let (base, start) = match collection {
      Collection::Major => (self.next_base(), 0),
      Collection::Minor if self.stress => (self.address(end), self.old),
      Collection::Minor => (self.address(self.old), self.old),
    };

    let mut survivors = Survivors {
      base,
      start,
      words: mem::take(&mut self.scratch),
    };

    if collection == Collection::Major {
      survivors.words.reserve(end + self.nursery);
    }

    let remembered = mem::take(&mut self.remembered);

    for cell in &remembered {
      self.words[*cell] = Header::Cell { remembered: false }.encode();
    }

    let mut count = 0;

    for root in roots {
      *root = self.forward(*root, &mut survivors);
      count += 1;
    }

    if collection == Collection::Minor {
      for cell in remembered {
        let value = Value::from_bits(self.words[cell + 1]);

        self.words[cell + 1] = self.forward(value, &mut survivors).bits();
      }
    }

    let mut position = 0;

    while position < survivors.words.len() {
      let header = Header::decode(survivors.words[position]);

      for index in position + 1..=position + header.values() {
        let value = Value::from_bits(survivors.words[index]);

        survivors.words[index] = self.forward(value, &mut survivors).bits();
      }

      position += header.size();
    }

    let Survivors { mut words, .. } = survivors;

    match collection {
      Collection::Major => {
        self.base = base;
        self.live = words.len();
        self.words = words;
      }
      Collection::Minor => {
        if self.stress {
          self.words[start..].fill(0);
        } else {
          self.words.truncate(start);
        }

        self.words.extend_from_slice(&words);

        words.clear();

        self.scratch = words;
      }
    }

    let survived = self.words.len() - start;

    self.collections += 1;
    self.old = self.words.len();

    let growth = match collection {
      Collection::Major => 0,
      Collection::Minor => (survived * 4)
        .min(self.old)
        .min(self.limit.saturating_sub(self.old)),
    };

    self.capacity =
      self.old + self.nursery().max(additional).max(count).max(growth);
  }

  pub(crate) fn entry(&self, address: u64) -> Option<(Value, Value, u64)> {
    let start = self.index(address);

    if Header::decode(self.words[start]) != Header::Entry {
      return None;
    }

    let [key, value, sequence] =
      *self.words[start + 1..].first_chunk::<3>().unwrap();

    Some((Value::from_bits(key), Value::from_bits(value), sequence))
  }

  fn forward(&mut self, value: Value, survivors: &mut Survivors) -> Value {
    let Some(address) = value.as_object() else {
      return value;
    };

    let start = self.index(address);

    if start < survivors.start {
      return value;
    }

    let header = Header::decode(self.words[start]);

    if let Header::Forward(address) = header {
      assert_ne!(address, Header::STALE, "stale value");

      return Value::object(address);
    }

    let address = survivors.next();

    if header == Header::Pair {
      let pair = self.words[start..].first_chunk::<3>().unwrap();
      survivors.words.extend(*pair);
    } else {
      survivors
        .words
        .extend_from_slice(&self.words[start..start + header.size()]);
    }

    self.words[start] = Header::Forward(address).encode();

    Value::object(address)
  }

  pub(crate) fn get(&self, address: u64) -> Object<'_> {
    let start = self.index(address);

    let header = Header::decode(self.words[start]);

    let body = &self.words[start + 1..start + header.size()];

    match header {
      Header::Cell { .. } => Object::Cell(Value::from_bits(body[0])),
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
        unreachable!("stale value")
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

  pub(crate) fn insert_child(
    &mut self,
    node: u64,
    bitmap: u32,
    index: usize,
    child: Value,
  ) -> Value {
    let node = self.index(node);

    let count = Header::decode(self.words[node]).values();

    let start = self.words.len();

    self.words.push(
      Header::Node {
        bitmap,
        children: count + 1,
      }
      .encode(),
    );

    self.words.extend_from_within(node + 1..=node + count);
    self.words.push(child.bits());
    self.words[start + 1 + index..].rotate_right(1);

    Value::object(self.address(start))
  }

  pub(crate) fn integer(&self, address: u64) -> Option<i64> {
    let start = self.index(address);

    matches!(Header::decode(self.words[start]), Header::Integer)
      .then(|| self.words[start + 1].cast_signed())
  }

  pub(crate) fn is_bloated(&self) -> bool {
    self.old > self.live * 2
  }

  pub(crate) fn is_full(&self, additional: usize) -> bool {
    self.stress || self.words.len() + additional > self.capacity
  }

  pub(crate) fn limit(&mut self, words: usize) {
    self.limit = words;
    self.capacity = self.capacity.min(self.old + self.nursery());
  }

  pub(crate) fn live(&self) -> usize {
    self.live
  }

  #[cfg(feature = "jit")]
  pub(crate) fn memory(&mut self) -> Memory<'_> {
    Memory {
      base: self.base,
      limit: if self.stress { 0 } else { self.capacity },
      words: &mut self.words,
    }
  }

  pub(crate) fn new(stress: bool, nursery: usize) -> Self {
    Self {
      base: Self::FIRST,
      capacity: nursery,
      collections: 0,
      limit: usize::MAX,
      live: 0,
      nursery,
      old: 0,
      remembered: Vec::new(),
      scratch: Vec::new(),
      stress,
      words: Vec::new(),
    }
  }

  pub(crate) fn next(&self) -> Collection {
    let major = if self.stress {
      self.collections.is_multiple_of(2)
    } else {
      self.is_bloated() && self.old > self.nursery
    };

    if major {
      Collection::Major
    } else {
      Collection::Minor
    }
  }

  fn next_base(&self) -> u64 {
    let end = self.address(self.words.len());

    if end > Value::PAYLOAD_MAX / 2 {
      Self::FIRST
    } else {
      end
    }
  }

  pub(crate) fn node(&self, address: u64) -> Option<(u32, &[Value])> {
    let start = self.index(address);

    let Header::Node { bitmap, children } = Header::decode(self.words[start])
    else {
      return None;
    };

    Some((
      bitmap,
      bytemuck::cast_slice(&self.words[start + 1..=start + children]),
    ))
  }

  fn nursery(&self) -> usize {
    self
      .limit
      .clamp(Self::MIN_NURSERY.min(self.nursery), self.nursery)
  }

  pub(crate) fn pair(&self, address: u64) -> Option<(Value, Value)> {
    let start = self.index(address);

    let [header, first, rest] = self.words.get(start..start + 3)? else {
      return None;
    };

    Header::is_pair(*header)
      .then(|| (Value::from_bits(*first), Value::from_bits(*rest)))
  }

  pub(crate) fn replace_child(
    &mut self,
    node: u64,
    index: usize,
    child: Value,
  ) -> Value {
    let node = self.index(node);

    let count = Header::decode(self.words[node]).values();

    let start = self.words.len();

    self.words.extend_from_within(node..=node + count);
    self.words[start + 1 + index] = child.bits();

    Value::object(self.address(start))
  }

  pub(crate) fn set_cell(&mut self, address: u64, value: Value) {
    let start = self.index(address);

    let header = Header::decode(self.words[start]);

    let Header::Cell { remembered } = header else {
      unreachable!("{header:?} is not a cell");
    };

    self.words[start + 1] = value.bits();

    if start < self.old
      && !remembered
      && let Some(address) = value.as_object()
      && self.index(address) >= self.old
    {
      self.words[start] = Header::Cell { remembered: true }.encode();
      self.remembered.push(start);
    }
  }

  pub(crate) fn shrink(&mut self) {
    self.capacity = self.words.len();
  }

  pub(crate) fn size(&self) -> usize {
    self.words.len()
  }

  pub(crate) fn text(&self, address: u64) -> Option<&[u8]> {
    let start = self.index(address);

    let Header::String(length) = Header::decode(self.words[start]) else {
      return None;
    };

    Some(&bytemuck::cast_slice(&self.words[start + 1..])[..length])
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
    let mut heap = Heap::new(false, Heap::NURSERY);

    heap.base = Value::PAYLOAD_MAX / 2;

    let mut root = heap.allocate(Object::String("foo"));

    heap.collect(Collection::Major, [&mut root], 0);

    assert_eq!(address(root), Heap::FIRST);
    assert_eq!(heap.get(Heap::FIRST), Object::String("foo"));
  }

  #[test]
  fn capacity_fits_additional_words() {
    let mut heap = Heap::new(false, Heap::NURSERY);

    assert!(heap.is_full(Heap::NURSERY + 1));

    heap.collect(Collection::Major, [], Heap::NURSERY + 1);

    assert_eq!(heap.capacity, Heap::NURSERY + 1);
  }

  #[test]
  fn cells_and_aggregates_are_traced() {
    let mut heap = Heap::new(false, Heap::NURSERY);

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

    heap.collect(Collection::Major, [&mut root], 0);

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
    let mut heap = Heap::new(false, Heap::NURSERY);

    heap.allocate(Object::String("foo"));

    let mut root = heap.allocate(Object::Integer(i64::MAX));

    heap.collect(Collection::Major, [&mut root], 0);

    assert_eq!(heap.words.len(), 2);
    assert_eq!(heap.get(address(root)), Object::Integer(i64::MAX));
  }

  #[test]
  fn shared_objects_are_copied_once() {
    let mut heap = Heap::new(false, Heap::NURSERY);

    let string = heap.allocate(Object::String("foo bar baz"));

    let mut root = heap.allocate(Object::Pair {
      first: string,
      rest: string,
    });

    heap.collect(Collection::Major, [&mut root], 0);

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
    let mut heap = Heap::new(false, Heap::NURSERY);

    let value = heap.allocate(Object::String("foo"));

    heap.collect(Collection::Major, [], 0);

    heap.get(address(value));
  }

  #[test]
  fn limits_shrink_the_nursery() {
    let mut heap = Heap::new(false, Heap::NURSERY);

    heap.limit(0);

    assert!(!heap.is_full(Heap::MIN_NURSERY));
    assert!(heap.is_full(Heap::MIN_NURSERY + 1));
  }

  #[test]
  fn minor_collections_keep_old_objects_in_place() {
    let mut heap = Heap::new(false, Heap::NURSERY);

    let mut old = heap.allocate(Object::String("foo"));

    heap.collect(Collection::Minor, [&mut old], 0);

    heap.allocate(Object::String("bar"));

    let mut root = heap.allocate(Object::Pair {
      first: old,
      rest: Value::EMPTY_LIST,
    });

    let mut kept = old;

    heap.collect(Collection::Minor, [&mut kept, &mut root], 0);

    assert_eq!(kept, old);
    assert_eq!(heap.words.len(), 5);
    assert_eq!(heap.pair(address(root)), Some((old, Value::EMPTY_LIST)));
  }

  #[test]
  fn nodes_are_copied_with_changes() {
    let mut heap = Heap::new(false, Heap::NURSERY);

    let [foo, bar, baz] = [1, 2, 3].map(|value| Value::integer(value).unwrap());

    let node = heap.allocate(Object::Node {
      bitmap: 0b101,
      children: &[foo, baz],
    });

    let inserted = heap.insert_child(address(node), 0b111, 1, bar);
    let replaced = heap.replace_child(address(node), 1, bar);

    assert_eq!(
      heap.node(address(inserted)),
      Some((0b111, [foo, bar, baz].as_slice()))
    );

    assert_eq!(
      heap.node(address(replaced)),
      Some((0b101, [foo, bar].as_slice()))
    );

    assert_eq!(
      heap.node(address(node)),
      Some((0b101, [foo, baz].as_slice()))
    );
  }

  #[test]
  fn nurseries_are_configurable() {
    let mut heap = Heap::new(false, 8);

    assert!(!heap.is_full(8));
    assert!(heap.is_full(9));

    heap.collect(Collection::Minor, [], 0);

    assert_eq!(heap.capacity, 8);
  }

  #[test]
  fn old_cells_keep_new_objects() {
    let mut heap = Heap::new(false, Heap::NURSERY);

    let mut cell = heap.allocate(Object::Cell(Value::NIL));

    heap.collect(Collection::Minor, [&mut cell], 0);

    for _ in 0..2 {
      let string = heap.allocate(Object::String("foo"));

      heap.set_cell(address(cell), Value::NIL);
      heap.set_cell(address(cell), string);
      heap.set_cell(address(cell), string);

      assert_eq!(heap.remembered.len(), 1);

      heap.collect(Collection::Minor, [&mut cell], 0);

      let Object::Cell(string) = heap.get(address(cell)) else {
        panic!("not a cell");
      };

      assert_eq!(heap.get(address(string)), Object::String("foo"));
      assert_eq!(heap.remembered.len(), 0);
    }

    assert_eq!(heap.next(), Collection::Minor);

    heap.collect(Collection::Major, [&mut cell], 0);

    assert_eq!(heap.words.len(), 4);
  }

  #[test]
  fn remembered_cells_are_moved_once() {
    let mut heap = Heap::new(false, Heap::NURSERY);

    let mut cell = heap.allocate(Object::Cell(Value::NIL));

    heap.collect(Collection::Minor, [&mut cell], 0);

    let mut pair = heap.allocate(Object::Pair {
      first: cell,
      rest: Value::EMPTY_LIST,
    });

    heap.set_cell(address(cell), pair);

    heap.collect(Collection::Major, [&mut cell, &mut pair], 0);

    assert_eq!(
      heap.get(address(pair)),
      Object::Pair {
        first: cell,
        rest: Value::EMPTY_LIST,
      }
    );

    let string = heap.allocate(Object::String("foo"));

    heap.set_cell(address(cell), string);

    assert_eq!(heap.remembered.len(), 1);
  }

  #[test]
  #[should_panic(expected = "stale value")]
  fn stale_values_are_detected_after_minor_collections() {
    let mut heap = Heap::new(true, Heap::NURSERY);

    let value = heap.allocate(Object::String("foo"));

    heap.collect(Collection::Minor, [], 0);

    heap.get(address(value));
  }
}
