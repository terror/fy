use super::*;

#[derive(Default)]
pub(crate) struct Inputs {
  calls: Vec<(usize, usize)>,
  values: Vec<Value>,
}

impl Inputs {
  pub(crate) fn get(&self, base: usize) -> Option<&[Value]> {
    let index = self.calls.binary_search_by_key(&base, |call| call.0).ok()?;

    let start = self.calls[index].1;

    let end = self
      .calls
      .get(index + 1)
      .map_or(self.values.len(), |(_, start)| *start);

    Some(&self.values[start..end])
  }

  pub(crate) fn iter_mut(&mut self) -> slice::IterMut<'_, Value> {
    self.values.iter_mut()
  }

  pub(crate) fn save(&mut self, base: usize, values: &[Value]) {
    while let Some((_, start)) = self.calls.pop_if(|call| call.0 >= base) {
      self.values.truncate(start);
    }

    self.calls.push((base, self.values.len()));

    self.values.extend_from_slice(values);
  }
}
