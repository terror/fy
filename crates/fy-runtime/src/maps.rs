use super::*;

impl Vm {
  const FLAT_WORDS: usize = 32;
  const HASH_DEPTH: usize = 3;
  const HASH_ITEMS: usize = 32;
  const LEVEL_BITS: u32 = 5;
  pub(crate) const MAP_WORDS: usize = 128;

  pub(crate) fn allocate_map(&mut self, entries: &[Value]) -> Value {
    if entries.len() <= Self::FLAT_WORDS {
      return self.heap.allocate(Object::Map(entries));
    }

    let empty = self.heap.allocate(Object::Node {
      bitmap: 0,
      children: &[],
    });

    let map = self.heap.allocate(Object::Trie {
      length: 0,
      next: 0,
      root: empty,
    });

    entries
      .chunks(2)
      .fold(map, |map, entry| self.map_put(map, entry[0], entry[1]))
  }

  fn hash(&self, value: Value, depth: usize) -> u64 {
    let mut hasher = self.hasher.build_hasher();

    match self.number(value) {
      Some(Number::Float(value)) => match Number::truncate(value) {
        Some(integer) if value.fract() == 0.0 => hasher.write_i64(integer),
        _ => hasher.write_u64(value.to_bits()),
      },
      Some(Number::Integer(value)) => hasher.write_i64(value),
      None => {
        let Some(address) = value.as_object() else {
          hasher.write_u64(value.bits());
          return hasher.finish();
        };

        if let Object::String(text) = self.heap.get(address) {
          return self.hash_text(text);
        }

        if depth == 0 {
          return hasher.finish();
        }

        match self.heap.get(address) {
          Object::Instance { fields, structure } => {
            hasher.write_usize(structure.index());

            for field in fields {
              hasher.write_u64(self.hash(*field, depth - 1));
            }
          }
          Object::Map(_) | Object::Trie { .. } => {
            let total = self
              .map_entries(value)
              .unwrap()
              .chunks(2)
              .map(|entry| {
                let mut hasher = self.hasher.build_hasher();
                hasher.write_u64(self.hash(entry[0], depth - 1));
                hasher.write_u64(self.hash(entry[1], depth - 1));
                hasher.finish()
              })
              .fold(0, u64::wrapping_add);

            hasher.write_u64(total);
          }
          Object::Pair { .. } => {
            let items = iter::successors(self.split(value), |(_, rest)| {
              self.split(*rest)
            });

            for (item, _) in items.take(Self::HASH_ITEMS) {
              hasher.write_u64(self.hash(item, depth - 1));
            }
          }
          Object::Place { name, .. } => hasher.write_usize(name.index()),
          _ => hasher.write_u64(value.bits()),
        }
      }
    }

    hasher.finish()
  }

  fn hash_text(&self, text: &str) -> u64 {
    let mut hasher = self.hasher.build_hasher();
    hasher.write(text.as_bytes());
    hasher.finish()
  }

  fn insert_child(
    &mut self,
    child: Value,
    shift: u32,
    hash: u64,
    entry: Value,
  ) -> (Value, bool) {
    let Object::Entry { key, sequence, .. } = self.heap.get(child.address())
    else {
      return self.insert_node(child, shift, hash, entry);
    };

    let Object::Entry {
      key: new, value, ..
    } = self.heap.get(entry.address())
    else {
      unreachable!("only entries are inserted");
    };

    if self.equal(key, new) {
      let entry = self.heap.allocate(Object::Entry {
        key,
        sequence,
        value,
      });

      return (entry, false);
    }

    let other = self.hash(key, Self::HASH_DEPTH);

    let empty = self.heap.allocate(Object::Node {
      bitmap: 0,
      children: &[],
    });

    let (node, _) = self.insert_node(empty, shift, other, child);

    self.insert_node(node, shift, hash, entry)
  }

  fn insert_node(
    &mut self,
    node: Value,
    shift: u32,
    hash: u64,
    entry: Value,
  ) -> (Value, bool) {
    let (bitmap, children) = self.node(node);

    let mut children = children.to_vec();

    let (bitmap, index, occupied) = if shift >= u64::BITS {
      let Object::Entry { key, .. } = self.heap.get(entry.address()) else {
        unreachable!("only entries are inserted");
      };

      let index = self.position(&children, key);

      (0, index.unwrap_or(children.len()), index.is_some())
    } else {
      let (bit, index) = Self::place(bitmap, shift, hash);

      (bitmap | bit, index, bitmap & bit != 0)
    };

    let added = if occupied {
      let (child, added) = self.insert_child(
        children[index],
        shift + Self::LEVEL_BITS,
        hash,
        entry,
      );

      children[index] = child;

      added
    } else {
      children.insert(index, entry);

      true
    };

    let node = self.heap.allocate(Object::Node {
      bitmap,
      children: &children,
    });

    (node, added)
  }

  pub(crate) fn map_entries(&self, map: Value) -> Result<Cow<'_, [Value]>> {
    let Some(address) = map.as_object() else {
      return Err(self.kind_error(Kind::Map, map));
    };

    match self.heap.get(address) {
      Object::Map(entries) => Ok(entries.into()),
      Object::Trie { length, root, .. } => {
        let mut entries = Vec::with_capacity(length);

        let mut pending = vec![root];

        while let Some(value) = pending.pop() {
          match self.heap.get(value.address()) {
            Object::Entry {
              key,
              sequence,
              value,
            } => entries.push((sequence, key, value)),
            _ => pending.extend(self.node(value).1),
          }
        }

        entries.sort_unstable_by_key(|(sequence, _, _)| *sequence);

        Ok(
          entries
            .into_iter()
            .flat_map(|(_, key, value)| [key, value])
            .collect::<Vec<Value>>()
            .into(),
        )
      }
      _ => Err(self.kind_error(Kind::Map, map)),
    }
  }

  pub(crate) fn map_get(
    &self,
    map: Value,
    key: Value,
  ) -> Result<Option<Value>> {
    self.map_kind(map)?;

    Ok(self.search(
      map,
      || self.hash(key, Self::HASH_DEPTH),
      |other| self.equal(other, key),
    ))
  }

  pub(crate) fn map_get_text(&self, map: Value, text: &str) -> Option<Value> {
    self.search(
      map,
      || self.hash_text(text),
      |other| self.string_value(other) == Some(text),
    )
  }

  pub(crate) fn map_kind(&self, map: Value) -> Result {
    if self.kind(map) == Kind::Map {
      Ok(())
    } else {
      Err(self.kind_error(Kind::Map, map))
    }
  }

  pub(crate) fn map_put(
    &mut self,
    map: Value,
    key: Value,
    value: Value,
  ) -> Value {
    match self.heap.get(map.address()) {
      Object::Trie { length, next, root } => {
        let hash = self.hash(key, Self::HASH_DEPTH);

        let entry = self.heap.allocate(Object::Entry {
          key,
          sequence: next,
          value,
        });

        let (root, added) = self.insert_node(root, 0, hash, entry);

        self.heap.allocate(Object::Trie {
          length: length + usize::from(added),
          next: next + 1,
          root,
        })
      }
      Object::Map(entries) => {
        let mut entries = entries.to_vec();

        self.insert(&mut entries, key, value);

        self.allocate_map(&entries)
      }
      object => unreachable!("{object:?} is not a map"),
    }
  }

  pub(crate) fn map_remove(&mut self, map: Value, key: Value) -> Value {
    match self.heap.get(map.address()) {
      Object::Trie { length, next, root } => {
        let hash = self.hash(key, Self::HASH_DEPTH);

        let Some(root) = self.remove_node(root, 0, hash, key) else {
          return map;
        };

        let map = self.heap.allocate(Object::Trie {
          length: length - 1,
          next,
          root,
        });

        if length * 4 > Self::FLAT_WORDS {
          return map;
        }

        let entries = self.map_entries(map).unwrap().into_owned();

        self.allocate_map(&entries)
      }
      Object::Map(entries) => {
        let entries = entries
          .chunks(2)
          .filter(|entry| !self.equal(entry[0], key))
          .flatten()
          .copied()
          .collect::<Vec<Value>>();

        self.allocate_map(&entries)
      }
      object => unreachable!("{object:?} is not a map"),
    }
  }

  fn node(&self, node: Value) -> (u32, &[Value]) {
    match self.heap.get(node.address()) {
      Object::Node { bitmap, children } => (bitmap, children),
      object => unreachable!("{object:?} is not a node"),
    }
  }

  fn place(bitmap: u32, shift: u32, hash: u64) -> (u32, usize) {
    let bit = 1 << (hash >> shift & ((1 << Self::LEVEL_BITS) - 1));

    let index = (bitmap & (bit - 1)).count_ones();

    (bit, usize::try_from(index).unwrap())
  }

  fn position(&self, entries: &[Value], key: Value) -> Option<usize> {
    entries.iter().position(|entry| {
      matches!(
        self.heap.get(entry.address()),
        Object::Entry { key: other, .. } if self.equal(other, key)
      )
    })
  }

  fn remove_node(
    &mut self,
    node: Value,
    shift: u32,
    hash: u64,
    key: Value,
  ) -> Option<Value> {
    let (bitmap, children) = self.node(node);

    let mut children = children.to_vec();

    let (bit, index) = if shift >= u64::BITS {
      (0, self.position(&children, key)?)
    } else {
      Self::place(bitmap, shift, hash)
    };

    if shift < u64::BITS && bitmap & bit == 0 {
      return None;
    }

    let child = children[index];

    let bitmap = if let Object::Entry { key: other, .. } =
      self.heap.get(child.address())
    {
      if !self.equal(other, key) {
        return None;
      }

      children.remove(index);

      bitmap & !bit
    } else {
      let child =
        self.remove_node(child, shift + Self::LEVEL_BITS, hash, key)?;

      children[index] = match self.node(child).1 {
        [only]
          if matches!(self.heap.get(only.address()), Object::Entry { .. }) =>
        {
          *only
        }
        _ => child,
      };

      bitmap
    };

    Some(self.heap.allocate(Object::Node {
      bitmap,
      children: &children,
    }))
  }

  fn search(
    &self,
    map: Value,
    hash: impl FnOnce() -> u64,
    matches: impl Fn(Value) -> bool,
  ) -> Option<Value> {
    let root = match self.heap.get(map.address()) {
      Object::Map(entries) => {
        return entries
          .chunks(2)
          .find(|entry| matches(entry[0]))
          .map(|entry| entry[1]);
      }
      Object::Trie { root, .. } => root,
      object => unreachable!("{object:?} is not a map"),
    };

    let hash = hash();

    let mut node = root;

    let mut shift = 0;

    loop {
      match self.heap.get(node.address()) {
        Object::Entry { key, value, .. } => {
          return matches(key).then_some(value);
        }
        _ if shift >= u64::BITS => {
          return self.node(node).1.iter().find_map(|entry| {
            match self.heap.get(entry.address()) {
              Object::Entry { key, value, .. } if matches(key) => Some(value),
              _ => None,
            }
          });
        }
        _ => {
          let (bitmap, children) = self.node(node);

          let (bit, index) = Self::place(bitmap, shift, hash);

          if bitmap & bit == 0 {
            return None;
          }

          node = children[index];

          shift += Self::LEVEL_BITS;
        }
      }
    }
  }
}
