use super::*;

pub(crate) struct Digest<'a> {
  budget: usize,
  hasher: DefaultHasher,
  store: &'a Store,
}

impl<'a> Digest<'a> {
  const BUDGET: usize = 128;

  fn entry(store: &'a Store, entry: &[Value], budget: usize) -> Result<u64> {
    let mut digest = Self::new(store, budget);

    for value in entry {
      digest.value(*value)?;
    }

    Ok(digest.hasher.finish())
  }

  fn new(store: &'a Store, budget: usize) -> Self {
    Self {
      budget,
      hasher: store.hasher.build_hasher(),
      store,
    }
  }

  fn object(&mut self, value: Value) -> Result {
    self.store.meter.work(1)?;

    match self.store.heap.get(value.address()) {
      Object::Closure {
        captures,
        prototype,
      } => {
        self.hasher.write_usize(prototype.index());

        for capture in captures {
          self.value(*capture)?;
        }
      }
      Object::Instance { fields, structure } => {
        self.hasher.write_usize(structure.index());

        for field in fields {
          self.value(*field)?;
        }
      }
      Object::Map(_) | Object::Trie { .. } => {
        let store = self.store;

        let entries = store.map_entries(value)?;

        let count = entries.len() / 2;

        store.meter.work(count)?;

        let share = self.budget / count.max(1);

        let total = entries
          .chunks(2)
          .map(|entry| Self::entry(store, entry, share))
          .try_fold(0u64, |total, hash| {
            Ok::<u64, Error>(total.wrapping_add(hash?))
          })?;

        self.hasher.write_u64(total);

        self.budget = self.budget.saturating_sub(count);
      }
      Object::Pair { .. } => {
        let mut list = value;

        let mut count = 0usize;

        while let Some((first, rest)) = self.store.split(list)
          && let Some(left) = self.budget.checked_sub(1)
        {
          self.budget = left;

          self.value(first)?;

          count += 1;

          list = rest;
        }

        self.hasher.write_usize(count);
      }
      Object::Place { name, .. } => self.hasher.write_usize(name.index()),
      Object::String(text) => {
        self.store.meter.work(text.len() / Store::TEXT_STEP)?;

        self.hasher.write(text.as_bytes());
      }
      Object::Cell(_) => {}
      Object::Entry { .. } | Object::Integer(_) | Object::Node { .. } => {
        unreachable!("internal objects aren't hashed, numbers come first")
      }
    }

    Ok(())
  }

  pub(crate) fn of(store: &'a Store, value: Value) -> Result<u64> {
    if let Some(address) = value.as_object()
      && let Some(text) = store.heap.text(address)
    {
      return Ok(Self::of_text(store, text));
    }

    let mut digest = Self::new(store, Self::BUDGET);

    digest.value(value)?;

    Ok(digest.hasher.finish())
  }

  pub(crate) fn of_text(store: &'a Store, text: &[u8]) -> u64 {
    let mut hasher = store.hasher.build_hasher();
    hasher.write(text);
    hasher.finish()
  }

  fn value(&mut self, value: Value) -> Result {
    match self.store.number(value) {
      None if value.as_object().is_none() => {
        self.hasher.write_u64(value.bits());
      }
      None => {
        if let Some(left) = self.budget.checked_sub(1) {
          self.budget = left;

          self.object(value)?;
        }
      }
      Some(Number::Float(value)) => match Number::truncate(value) {
        Some(integer) if value.fract() == 0.0 => self.hasher.write_i64(integer),
        _ => self.hasher.write_u64(value.to_bits()),
      },
      Some(Number::Integer(value)) => self.hasher.write_i64(value),
    }

    Ok(())
  }
}
