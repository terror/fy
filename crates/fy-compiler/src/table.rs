use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Table<I, T> {
  items: Vec<T>,
  marker: PhantomData<I>,
}

impl<I, T> Default for Table<I, T> {
  fn default() -> Self {
    Self {
      items: Vec::new(),
      marker: PhantomData,
    }
  }
}

impl<'a, I, T> IntoIterator for &'a Table<I, T> {
  type IntoIter = slice::Iter<'a, T>;
  type Item = &'a T;

  fn into_iter(self) -> Self::IntoIter {
    self.items.iter()
  }
}

impl<'a, I, T> IntoIterator for &'a mut Table<I, T> {
  type IntoIter = slice::IterMut<'a, T>;
  type Item = &'a mut T;

  fn into_iter(self) -> Self::IntoIter {
    self.items.iter_mut()
  }
}

impl<I: Id, T> ops::Index<I> for Table<I, T> {
  type Output = T;

  #[inline]
  fn index(&self, id: I) -> &T {
    &self.items[id.index()]
  }
}

impl<I: Id, T> ops::IndexMut<I> for Table<I, T> {
  #[inline]
  fn index_mut(&mut self, id: I) -> &mut T {
    &mut self.items[id.index()]
  }
}

impl<I: Id, T> Table<I, T> {
  pub fn entries(&self) -> impl Iterator<Item = (I, &T)> {
    self
      .items
      .iter()
      .enumerate()
      .map(|(index, item)| (I::new(index), item))
  }

  pub fn get(&self, id: I) -> Option<&T> {
    self.items.get(id.index())
  }

  pub fn is_empty(&self) -> bool {
    self.items.is_empty()
  }

  pub fn iter(&self) -> slice::Iter<'_, T> {
    self.items.iter()
  }

  pub fn iter_mut(&mut self) -> slice::IterMut<'_, T> {
    self.items.iter_mut()
  }

  pub fn len(&self) -> usize {
    self.items.len()
  }

  pub fn next(&self) -> I {
    I::new(self.items.len())
  }

  pub fn pop(&mut self) -> Option<T> {
    self.items.pop()
  }

  pub fn position(&self, f: impl FnMut(&T) -> bool) -> Option<I> {
    self.items.iter().position(f).map(I::new)
  }

  pub fn push(&mut self, item: T) -> I {
    let id = self.next();

    self.items.push(item);

    id
  }

  pub fn truncate(&mut self, id: I) {
    self.items.truncate(id.index());
  }
}

impl<I, T> From<Vec<T>> for Table<I, T> {
  fn from(items: Vec<T>) -> Self {
    Self {
      items,
      marker: PhantomData,
    }
  }
}

impl<I, T> FromIterator<T> for Table<I, T> {
  fn from_iter<U: IntoIterator<Item = T>>(items: U) -> Self {
    items.into_iter().collect::<Vec<T>>().into()
  }
}
