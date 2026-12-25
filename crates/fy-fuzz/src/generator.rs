use super::*;

mod expressions;
mod patterns;
mod statements;

pub(crate) struct Generator<'a, 'b> {
  count: usize,
  functions: Vec<Signature>,
  input: &'b mut Unstructured<'a>,
  variables: Vec<(String, Kind)>,
}

impl<'a, 'b> Generator<'a, 'b> {
  const DEPTH: usize = 5;
  const KEYS: [&'static str; 3] = ["a", "b", "c"];
  const STATEMENTS: usize = 12;

  fn body(
    &mut self,
    names: Vec<(String, Kind)>,
    kind: Kind,
    depth: usize,
  ) -> String {
    self.scoped(names, |this| this.expression(kind, depth))
  }

  fn call(&mut self, name: &str, kinds: &[Kind], depth: usize) -> String {
    kinds.iter().fold(format!("({name}"), |call, kind| {
      format!("{call} {}", self.expression(*kind, depth))
    }) + ")"
  }

  fn choose(&mut self, count: usize) -> usize {
    self.input.int_in_range(0..=count - 1).unwrap()
  }

  fn function(
    &mut self,
    parameters: &[Kind],
    result: Kind,
    depth: usize,
  ) -> String {
    let names = parameters
      .iter()
      .map(|kind| (self.name(), *kind))
      .collect::<Vec<(String, Kind)>>();

    let parameters = Self::list_names(&names);

    let body = self.body(names, result, depth);

    format!("(fn ({parameters}) {body})")
  }

  fn join(
    &mut self,
    count: usize,
    mut f: impl FnMut(&mut Self) -> String,
  ) -> String {
    (0..count)
      .map(|_| f(self))
      .collect::<Vec<String>>()
      .join(" ")
  }

  fn key(&mut self) -> &'static str {
    self.pick(&Self::KEYS)
  }

  fn kind(&mut self) -> Kind {
    self.pick(&Kind::ALL)
  }

  fn list_names(names: &[(String, Kind)]) -> String {
    names
      .iter()
      .map(|(name, _)| name.as_str())
      .collect::<Vec<&str>>()
      .join(" ")
  }

  fn name(&mut self) -> String {
    self.count += 1;

    if !self.variables.is_empty() && self.choose(8) == 7 {
      let index = self.choose(self.variables.len());

      let name = &self.variables[index].0;

      if name.starts_with('v') {
        return format!("{name}x{}", self.count);
      }
    }

    format!("v{}", self.count)
  }

  pub(crate) fn new(input: &'b mut Unstructured<'a>) -> Self {
    Self {
      count: 0,
      functions: Vec::new(),
      input,
      variables: Vec::new(),
    }
  }

  fn pick<T: Copy>(&mut self, items: &[T]) -> T {
    items[self.choose(items.len())]
  }

  pub(crate) fn program(mut self) -> String {
    let mut source = String::from("(struct Point x y: 0)\n");

    for _ in 0..=self.choose(Self::STATEMENTS) {
      source.push_str(&self.top_level());
      source.push('\n');
    }

    let names = Self::list_names(&self.variables);

    let kind = self.kind();

    let value = self.expression(kind, Self::DEPTH);

    source + &format!("(print [{names}])\n{value}\n")
  }

  fn scoped<T>(
    &mut self,
    names: Vec<(String, Kind)>,
    f: impl FnOnce(&mut Self) -> T,
  ) -> T {
    let count = self.variables.len();

    self.variables.extend(names);

    let value = f(self);

    self.variables.truncate(count);

    value
  }

  fn variable(&mut self, depth: usize) -> (String, String, Kind) {
    let kind = self.kind();

    let value = self.expression(kind, depth);

    (self.name(), value, kind)
  }
}
