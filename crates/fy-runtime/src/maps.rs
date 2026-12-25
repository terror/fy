use super::*;

impl Vm {
  const FLAT_WORDS: usize = 32;
  const HASH_BUDGET: usize = 128;
  const LEVEL_BITS: u32 = 5;
  pub(crate) const MAP_WORDS: usize = 128;

  pub(crate) fn allocate_map(&mut self, entries: &[Value]) -> Result<Value> {
    if entries.len() <= Self::FLAT_WORDS {
      return Ok(self.heap.allocate(Object::Map(entries)));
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
      .try_fold(map, |map, entry| self.map_put(map, entry[0], entry[1]))
  }

  fn entry(&self, entry: Value) -> (Value, Value) {
    match self.heap.get(entry.address()) {
      Object::Entry { key, value, .. } => (key, value),
      object => unreachable!("{object:?} is not an entry"),
    }
  }

  fn entry_position(
    &self,
    entries: &[Value],
    key: Value,
  ) -> Result<Option<usize>> {
    let keys = entries.iter().map(|entry| self.entry(*entry).0);

    Self::position(keys, |other| self.equal(other, key))
  }

  fn hash(&self, value: Value) -> Result<u64> {
    if let Some(text) = self.string_value(value) {
      return Ok(self.hash_text(text));
    }

    let mut hasher = self.hasher.build_hasher();

    let mut budget = Self::HASH_BUDGET;

    self.hash_value(value, &mut budget, &mut hasher)?;

    Ok(hasher.finish())
  }

  fn hash_entry(&self, entry: &[Value], mut budget: usize) -> Result<u64> {
    let mut hasher = self.hasher.build_hasher();

    for value in entry {
      self.hash_value(*value, &mut budget, &mut hasher)?;
    }

    Ok(hasher.finish())
  }

  fn hash_object(
    &self,
    value: Value,
    budget: &mut usize,
    hasher: &mut impl Hasher,
  ) -> Result {
    self.meter.work(1)?;

    match self.heap.get(value.address()) {
      Object::Closure {
        captures,
        prototype,
      } => {
        hasher.write_usize(prototype.index());

        for capture in captures {
          self.hash_value(*capture, budget, hasher)?;
        }
      }
      Object::Instance { fields, structure } => {
        hasher.write_usize(structure.index());

        for field in fields {
          self.hash_value(*field, budget, hasher)?;
        }
      }
      Object::Map(_) | Object::Trie { .. } => {
        let entries = self.map_entries(value)?;

        let count = entries.len() / 2;

        self.meter.work(count)?;

        let share = *budget / count.max(1);

        let total = entries
          .chunks(2)
          .map(|entry| self.hash_entry(entry, share))
          .try_fold(0u64, |total, hash| {
            Ok::<u64, Error>(total.wrapping_add(hash?))
          })?;

        hasher.write_u64(total);

        *budget = budget.saturating_sub(count);
      }
      Object::Pair { .. } => {
        let mut list = value;

        let mut count = 0usize;

        while let Some((first, rest)) = self.split(list)
          && let Some(left) = budget.checked_sub(1)
        {
          *budget = left;

          self.hash_value(first, budget, hasher)?;

          count += 1;

          list = rest;
        }

        hasher.write_usize(count);
      }
      Object::Place { name, .. } => hasher.write_usize(name.index()),
      Object::String(text) => {
        self.meter.work(text.len() / Self::TEXT_STEP)?;

        hasher.write(text.as_bytes());
      }
      Object::Cell(_) => {}
      Object::Entry { .. } | Object::Integer(_) | Object::Node { .. } => {
        unreachable!("internal objects aren't hashed, numbers come first")
      }
    }

    Ok(())
  }

  fn hash_text(&self, text: &str) -> u64 {
    let mut hasher = self.hasher.build_hasher();
    hasher.write(text.as_bytes());
    hasher.finish()
  }

  fn hash_value(
    &self,
    value: Value,
    budget: &mut usize,
    hasher: &mut impl Hasher,
  ) -> Result {
    match self.number(value) {
      None if value.as_object().is_none() => hasher.write_u64(value.bits()),
      None => {
        if let Some(left) = budget.checked_sub(1) {
          *budget = left;

          self.hash_object(value, budget, hasher)?;
        }
      }
      Some(Number::Float(value)) => match Number::truncate(value) {
        Some(integer) if value.fract() == 0.0 => hasher.write_i64(integer),
        _ => hasher.write_u64(value.to_bits()),
      },
      Some(Number::Integer(value)) => hasher.write_i64(value),
    }

    Ok(())
  }

  fn insert_child(
    &mut self,
    child: Value,
    shift: u32,
    hash: u64,
    entry: Value,
  ) -> Result<(Value, bool)> {
    let Object::Entry { key, sequence, .. } = self.heap.get(child.address())
    else {
      return self.insert_node(child, shift, hash, entry);
    };

    let (new, value) = self.entry(entry);

    if self.equal(key, new)? {
      let entry = self.heap.allocate(Object::Entry {
        key,
        sequence,
        value,
      });

      return Ok((entry, false));
    }

    let other = self.hash(key)?;

    let empty = self.heap.allocate(Object::Node {
      bitmap: 0,
      children: &[],
    });

    let (node, _) = self.insert_node(empty, shift, other, child)?;

    self.insert_node(node, shift, hash, entry)
  }

  fn insert_node(
    &mut self,
    node: Value,
    shift: u32,
    hash: u64,
    entry: Value,
  ) -> Result<(Value, bool)> {
    let (bitmap, children) = self.node(node);

    let mut children = children.to_vec();

    let (bitmap, index, occupied) = if shift >= u64::BITS {
      let (key, _) = self.entry(entry);

      self.meter.work(children.len())?;

      let index = self.entry_position(&children, key)?;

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
      )?;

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

    Ok((node, added))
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

  pub(crate) fn map_find(
    &self,
    map: Value,
    key: Value,
    depth: usize,
  ) -> Result<Option<Value>> {
    self.search(
      map,
      || self.hash(key),
      |other| self.equal_nested(other, key, depth),
    )
  }

  pub(crate) fn map_get(
    &self,
    map: Value,
    key: Value,
  ) -> Result<Option<Value>> {
    self.map_kind(map)?;

    self.map_find(map, key, 0)
  }

  pub(crate) fn map_get_text(
    &self,
    map: Value,
    text: &str,
  ) -> Result<Option<Value>> {
    self.search(
      map,
      || Ok(self.hash_text(text)),
      |other| Ok(self.string_value(other) == Some(text)),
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
  ) -> Result<Value> {
    match self.heap.get(map.address()) {
      Object::Trie { length, next, root } => {
        let hash = self.hash(key)?;

        let entry = self.heap.allocate(Object::Entry {
          key,
          sequence: next,
          value,
        });

        let (root, added) = self.insert_node(root, 0, hash, entry)?;

        Ok(self.heap.allocate(Object::Trie {
          length: length + usize::from(added),
          next: next + 1,
          root,
        }))
      }
      Object::Map(entries) => {
        let mut entries = entries.to_vec();

        self.insert(&mut entries, key, value)?;

        self.allocate_map(&entries)
      }
      object => unreachable!("{object:?} is not a map"),
    }
  }

  pub(crate) fn map_remove(&mut self, map: Value, key: Value) -> Result<Value> {
    match self.heap.get(map.address()) {
      Object::Trie { length, next, root } => {
        let hash = self.hash(key)?;

        let Some(root) = self.remove_node(root, 0, hash, key)? else {
          return Ok(map);
        };

        let map = self.heap.allocate(Object::Trie {
          length: length - 1,
          next,
          root,
        });

        if length * 4 > Self::FLAT_WORDS {
          return Ok(map);
        }

        let entries = self.map_entries(map)?.into_owned();

        self.allocate_map(&entries)
      }
      Object::Map(entries) => {
        let mut entries = entries.to_vec();

        let keys = entries.iter().copied().step_by(2);

        match Self::position(keys, |other| self.equal(other, key))? {
          None => Ok(map),
          Some(index) => {
            entries.drain(2 * index..2 * index + 2);

            self.allocate_map(&entries)
          }
        }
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

  fn remove_node(
    &mut self,
    node: Value,
    shift: u32,
    hash: u64,
    key: Value,
  ) -> Result<Option<Value>> {
    let (bitmap, children) = self.node(node);

    let mut children = children.to_vec();

    let (bit, index) = if shift >= u64::BITS {
      self.meter.work(children.len())?;

      (0, self.entry_position(&children, key)?)
    } else {
      let (bit, index) = Self::place(bitmap, shift, hash);

      (bit, (bitmap & bit != 0).then_some(index))
    };

    let Some(index) = index else {
      return Ok(None);
    };

    let child = children[index];

    let bitmap = if let Object::Entry { key: other, .. } =
      self.heap.get(child.address())
    {
      if !self.equal(other, key)? {
        return Ok(None);
      }

      children.remove(index);

      bitmap & !bit
    } else {
      let shift = shift + Self::LEVEL_BITS;

      let Some(child) = self.remove_node(child, shift, hash, key)? else {
        return Ok(None);
      };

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

    Ok(Some(self.heap.allocate(Object::Node {
      bitmap,
      children: &children,
    })))
  }

  fn search(
    &self,
    map: Value,
    hash: impl FnOnce() -> Result<u64>,
    matches: impl Fn(Value) -> Result<bool>,
  ) -> Result<Option<Value>> {
    let root = match self.heap.get(map.address()) {
      Object::Map(entries) => {
        let keys = entries.iter().copied().step_by(2);

        return Ok(
          Self::position(keys, matches)?.map(|index| entries[2 * index + 1]),
        );
      }
      Object::Trie { root, .. } => root,
      object => unreachable!("{object:?} is not a map"),
    };

    let hash = hash()?;

    let mut node = root;

    let mut shift = 0;

    loop {
      let (bitmap, children) = match self.heap.get(node.address()) {
        Object::Entry { key, value, .. } => {
          return Ok(matches(key)?.then_some(value));
        }
        _ => self.node(node),
      };

      if shift >= u64::BITS {
        let keys = children.iter().map(|entry| self.entry(*entry).0);

        return Ok(
          Self::position(keys, matches)?
            .map(|index| self.entry(children[index]).1),
        );
      }

      let (bit, index) = Self::place(bitmap, shift, hash);

      if bitmap & bit == 0 {
        return Ok(None);
      }

      node = children[index];

      shift += Self::LEVEL_BITS;
    }
  }
}
