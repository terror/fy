use super::*;

pub(crate) struct LintContext<'a> {
  body: &'a Expression,
  pub(crate) index: &'a Index,
  is_builtin: &'a dyn Fn(&str) -> bool,
  raises: BTreeSet<(usize, usize)>,
  used: BTreeSet<(usize, usize)>,
}

impl<'a> LintContext<'a> {
  pub(crate) fn expressions(&self) -> Vec<&'a Expression> {
    let mut expressions = Vec::new();

    let mut stack = vec![self.body];

    while let Some(expression) = stack.pop() {
      expressions.push(expression);
      stack.extend(expression.children());
    }

    expressions
  }

  pub(crate) fn is_builtin(&self, name: &str) -> bool {
    (self.is_builtin)(name)
  }

  pub(crate) fn is_raise(&self, expression: &Expression) -> bool {
    matches!(
      &expression.kind,
      ExpressionKind::Call { function, .. }
        if self.raises.contains(&Self::key(function.span))
    )
  }

  fn key(span: Span) -> (usize, usize) {
    (span.start, span.end)
  }

  pub(crate) fn new(
    body: &'a Expression,
    index: &'a Index,
    is_builtin: &'a dyn Fn(&str) -> bool,
  ) -> Self {
    let mut raises = BTreeSet::new();

    let mut used = BTreeSet::new();

    for Occurrence { referent, span, .. } in &index.occurrences {
      match referent {
        Referent::Builtin(name) if name == "raise" => {
          raises.insert(Self::key(*span));
        }
        Referent::Builtin(_) | Referent::Member { .. } => {}
        Referent::Symbol(symbol) => {
          let definition = index.symbols[*symbol].definition;

          if *span != definition {
            used.insert(Self::key(definition));
          }
        }
      }
    }

    Self {
      body,
      index,
      is_builtin,
      raises,
      used,
    }
  }

  pub(crate) fn unused(
    &self,
    filter: impl Fn(&Symbol) -> bool,
  ) -> Vec<(Span, String)> {
    self
      .index
      .symbols
      .iter()
      .filter(|symbol| {
        filter(symbol)
          && !symbol.name.starts_with('_')
          && !self.used.contains(&Self::key(symbol.definition))
      })
      .map(|symbol| {
        (
          symbol.definition,
          format!("`{}` is never used", symbol.name),
        )
      })
      .collect()
  }
}
