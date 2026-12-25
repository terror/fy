use super::*;

pub(crate) struct Quoter<'r, 'a, E: Environment> {
  analyzer: &'r mut Analyzer<'a, E>,
}

impl<'r, 'a, E: Environment> Quoter<'r, 'a, E> {
  fn list(items: Vec<(Argument, Expression)>) -> ExpressionKind {
    let constant = items.iter().all(|(argument, expression)| {
      *argument == Argument::Positional
        && matches!(expression.kind, ExpressionKind::Constant(_))
    });

    if !constant {
      return ExpressionKind::List(items);
    }

    ExpressionKind::Constant(Literal::List(
      items
        .into_iter()
        .filter_map(|(_, expression)| match expression.kind {
          ExpressionKind::Constant(literal) => Some(literal),
          _ => None,
        })
        .collect(),
    ))
  }

  fn map(entries: Vec<(Literal, Expression)>) -> ExpressionKind {
    let constant = entries
      .iter()
      .all(|(_, value)| matches!(value.kind, ExpressionKind::Constant(_)));

    if !constant {
      return ExpressionKind::Map(
        entries
          .into_iter()
          .map(|(key, value)| (Some(key), value))
          .collect(),
      );
    }

    ExpressionKind::Constant(Literal::Map(
      entries
        .into_iter()
        .filter_map(|(key, value)| match value.kind {
          ExpressionKind::Constant(literal) => Some((key, literal)),
          _ => None,
        })
        .collect(),
    ))
  }

  pub(crate) fn new(analyzer: &'r mut Analyzer<'a, E>) -> Self {
    Self { analyzer }
  }

  pub(crate) fn quasiquote(&mut self, datum: &Datum) -> Result<ExpressionKind> {
    Ok(self.quoted(datum, Some(0))?.kind)
  }

  pub(crate) fn quote(&mut self, datum: &Datum) -> Result<Literal> {
    match self.quoted(datum, None)?.kind {
      ExpressionKind::Constant(literal) => Ok(literal),
      kind => unreachable!("{kind:?} is not a constant"),
    }
  }

  fn quoted(
    &mut self,
    datum: &Datum,
    level: Option<usize>,
  ) -> Result<Expression> {
    Ok(Expression {
      kind: grow(|| self.quoted_kind(datum, level))?,
      span: datum.span,
    })
  }

  fn quoted_entry(
    &mut self,
    datum: &Datum,
    level: Option<usize>,
  ) -> Result<(Literal, Expression)> {
    match &datum.kind {
      DatumKind::Pair {
        key,
        value: Some(value),
        ..
      } => Ok((Literal::from(key), self.quoted(value, level)?)),
      _ => Err(CompileError::new(CompileErrorKind::MapEntry, datum.span)),
    }
  }

  fn quoted_item(
    &mut self,
    datum: &Datum,
    level: Option<usize>,
  ) -> Result<(Argument, Expression)> {
    match &datum.kind {
      DatumKind::Prefixed {
        datum,
        prefix: Prefix::Splice,
      } if level == Some(0) => {
        Ok((Argument::Spread, self.analyzer.expression(datum)))
      }
      _ => Ok((Argument::Positional, self.quoted(datum, level)?)),
    }
  }

  fn quoted_kind(
    &mut self,
    datum: &Datum,
    level: Option<usize>,
  ) -> Result<ExpressionKind> {
    let span = datum.span;

    let constant = ExpressionKind::Constant;

    Ok(match &datum.kind {
      DatumKind::Accessor(name) => {
        let name = self.quoted_symbol(name, span);
        self.tagged(".", span, vec![name])
      }
      DatumKind::Arm { pattern, result } => {
        let items =
          vec![self.quoted(pattern, level)?, self.quoted(result, level)?];

        self.tagged("=>", span, items)
      }
      DatumKind::Boolean(value) => constant(Literal::Boolean(*value)),
      DatumKind::Ellipsis => self.quoted_symbol("...", span).kind,
      DatumKind::Float(value) => constant(Literal::Float(*value)),
      DatumKind::Form(items) | DatumKind::List(items) => Self::list(
        items
          .iter()
          .map(|item| self.quoted_item(item, level))
          .collect::<Result<Vec<(Argument, Expression)>>>()?,
      ),
      DatumKind::Integer(value) => constant(Literal::Integer(*value)),
      DatumKind::Map(items) => {
        distinct_keys(items)?;

        Self::map(
          items
            .iter()
            .map(|item| self.quoted_entry(item, level))
            .collect::<Result<Vec<(Literal, Expression)>>>()?,
        )
      }
      DatumKind::Nil => constant(Literal::Nil),
      DatumKind::Pair { key, value, .. } => {
        let key = match key {
          Key::Integer(_) | Key::String(_) => Expression {
            kind: constant(Literal::from(key)),
            span,
          },
          Key::Symbol(name) => self.quoted_symbol(&name.text, span),
        };

        let value = value
          .as_deref()
          .map(|value| self.quoted(value, level))
          .transpose()?;

        self.tagged(":", span, iter::once(key).chain(value).collect())
      }
      DatumKind::Path { fields, object } => {
        let object = self.quoted(object, level)?;

        let items = iter::once(object)
          .chain(fields.iter().map(|field| self.quoted_symbol(field, span)))
          .collect();

        self.tagged(".", span, items)
      }
      DatumKind::Prefixed { datum, prefix } => {
        self.quoted_prefix(datum, *prefix, level, span)?
      }
      DatumKind::Spread(datum) => {
        let datum = self.quoted(datum, level)?;
        self.tagged("&", span, vec![datum])
      }
      DatumKind::String(segments) => match segments.as_slice() {
        [] => constant(Literal::String(String::new())),
        [Segment::Text(text)] => constant(Literal::String(text.clone())),
        segments => {
          let segments = segments
            .iter()
            .map(|segment| match segment {
              Segment::Hole(datum) => self.quoted(datum, level),
              Segment::Text(text) => Ok(Expression {
                kind: constant(Literal::String(text.clone())),
                span,
              }),
            })
            .collect::<Result<Vec<Expression>>>()?;

          self.tagged("interpolate", span, segments)
        }
      },
      DatumKind::Symbol(name) => self.quoted_symbol(&name.text, span).kind,
    })
  }

  fn quoted_prefix(
    &mut self,
    datum: &Datum,
    prefix: Prefix,
    level: Option<usize>,
    span: Span,
  ) -> Result<ExpressionKind> {
    let (name, level) = match (prefix, level) {
      (Prefix::Quasiquote, level) => {
        ("quasiquote", level.map(|level| level + 1))
      }
      (Prefix::Quote, level) => ("quote", level),
      (Prefix::Splice, Some(0)) => {
        return Err(CompileError::new(
          CompileErrorKind::Unexpected {
            text: prefix.text(),
          },
          span,
        ));
      }
      (Prefix::Splice, level) => {
        ("unquote-splice", level.map(|level| level - 1))
      }
      (Prefix::Unquote, Some(0)) => {
        return Ok(self.analyzer.expression(datum).kind);
      }
      (Prefix::Unquote, level) => ("unquote", level.map(|level| level - 1)),
    };

    let datum = self.quoted(datum, level)?;

    Ok(self.tagged(name, span, vec![datum]))
  }

  fn quoted_symbol(&mut self, name: &str, span: Span) -> Expression {
    Expression {
      kind: ExpressionKind::Constant(Literal::Symbol(
        self.analyzer.resolver.environment.intern(name),
      )),
      span,
    }
  }

  fn tagged(
    &mut self,
    name: &str,
    span: Span,
    items: Vec<Expression>,
  ) -> ExpressionKind {
    let head = self.quoted_symbol(name, span);

    Self::list(
      iter::once(head)
        .chain(items)
        .map(|item| (Argument::Positional, item))
        .collect(),
    )
  }
}
