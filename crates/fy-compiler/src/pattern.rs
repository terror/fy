use super::*;

#[derive(Debug)]
pub(crate) enum Pattern {
  Any,
  Constant(Literal),
  Guard {
    pattern: Box<Self>,
    test: Box<Expression>,
  },
  Instance {
    fields: Vec<(FieldId, Self)>,
    structure: StructureId,
  },
  List {
    items: Vec<Self>,
    rest: Option<Box<Self>>,
  },
  Map {
    entries: Vec<(Literal, Self)>,
    rest: Option<Box<Self>>,
  },
  Or(Vec<Self>),
  Variable(Rc<Variable>),
}

impl Pattern {
  pub(crate) fn expressions(&self) -> Vec<&Expression> {
    let mut expressions = Vec::<&Expression>::new();
    let mut stack = vec![self];

    while let Some(pattern) = stack.pop() {
      match pattern {
        Self::Any | Self::Constant(_) | Self::Variable(_) => {}
        Self::Guard { pattern, test } => {
          expressions.push(test);
          stack.push(pattern);
        }
        Self::Instance { fields, .. } => {
          stack.extend(fields.iter().map(|(_, pattern)| pattern));
        }
        Self::List { items, rest } => {
          stack.extend(items);
          stack.extend(rest.as_deref());
        }
        Self::Map { entries, rest } => {
          stack.extend(entries.iter().map(|(_, pattern)| pattern));
          stack.extend(rest.as_deref());
        }
        Self::Or(patterns) => stack.extend(patterns),
      }
    }

    expressions
  }

  pub(crate) fn variables(&self) -> Vec<Rc<Variable>> {
    match self {
      Self::Any | Self::Constant(_) => Vec::new(),
      Self::Guard { pattern, .. } => pattern.variables(),
      Self::Instance { fields, .. } => fields
        .iter()
        .flat_map(|(_, pattern)| pattern.variables())
        .collect(),
      Self::List { items, rest } => items
        .iter()
        .chain(rest.as_deref())
        .flat_map(Self::variables)
        .collect(),
      Self::Map { entries, rest } => entries
        .iter()
        .map(|(_, pattern)| pattern)
        .chain(rest.as_deref())
        .flat_map(Self::variables)
        .collect(),
      Self::Or(patterns) => patterns[0].variables(),
      Self::Variable(variable) => vec![variable.clone()],
    }
  }
}
