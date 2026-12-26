use super::*;

pub(crate) struct LintContext<'a> {
  divergence: Divergence,
  expressions: Vec<&'a Expression>,
  pub(crate) index: &'a Index,
  is_builtin: &'a dyn Fn(&str) -> bool,
  used: BTreeSet<(usize, usize)>,
}

impl<'a> LintContext<'a> {
  pub(crate) fn diverges(&self, expression: &Expression) -> bool {
    self.divergence.contains(expression)
  }

  pub(crate) fn expressions(&self) -> &[&'a Expression] {
    &self.expressions
  }

  pub(crate) fn is_builtin(&self, name: &str) -> bool {
    (self.is_builtin)(name)
  }

  pub(crate) fn new(
    body: &'a Expression,
    index: &'a Index,
    is_builtin: &'a dyn Fn(&str) -> bool,
  ) -> Self {
    let mut expressions = Vec::new();

    let mut stack = vec![body];

    while let Some(expression) = stack.pop() {
      expressions.push(expression);
      stack.extend(expression.children());
    }

    let used = index
      .occurrences
      .iter()
      .filter_map(|occurrence| {
        let Referent::Symbol(symbol) = &occurrence.referent else {
          return None;
        };

        let definition = index.symbols[*symbol].definition;

        (occurrence.span != definition)
          .then_some((definition.start, definition.end))
      })
      .collect();

    Self {
      divergence: Divergence::new(&expressions, index),
      expressions,
      index,
      is_builtin,
      used,
    }
  }

  pub(crate) fn unused(
    &self,
    filter: impl Fn(&Symbol) -> bool,
  ) -> Vec<Finding> {
    self
      .index
      .symbols
      .iter()
      .filter(|symbol| {
        let Span { end, start } = symbol.definition;

        filter(symbol)
          && !symbol.name.starts_with('_')
          && !self.used.contains(&(start, end))
      })
      .map(|symbol| {
        Finding::new(
          symbol.definition,
          format!("`{}` is never used", symbol.name),
        )
      })
      .collect()
  }
}
