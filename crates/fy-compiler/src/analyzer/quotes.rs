use super::*;

impl<E: Environment> Analyzer<'_, E> {
  pub(super) fn key(key: &Key) -> Literal {
    match key {
      Key::Integer(key) => Literal::Integer(*key),
      Key::String(key) => Literal::String(key.clone()),
      Key::Symbol(key) => Literal::String(key.text.clone()),
    }
  }

  pub(super) fn quasiquote(&mut self, datum: &Datum) -> Result<ExpressionKind> {
    match &datum.kind {
      DatumKind::Form(items) | DatumKind::List(items) => {
        Ok(ExpressionKind::List(
          items
            .iter()
            .map(|item| match &item.kind {
              DatumKind::Prefixed {
                datum,
                prefix: Prefix::Splice,
              } => Ok((Argument::Spread, self.expression(datum))),
              _ => Ok((
                Argument::Positional,
                Expression {
                  kind: grow(|| self.quasiquote(item))?,
                  span: item.span,
                },
              )),
            })
            .collect::<Result<Vec<(Argument, Expression)>>>()?,
        ))
      }
      DatumKind::Prefixed {
        datum,
        prefix: Prefix::Unquote,
      } => Ok(self.expression(datum).kind),
      _ => Ok(ExpressionKind::Constant(self.quote(datum)?)),
    }
  }

  pub(super) fn quote(&mut self, datum: &Datum) -> Result<Literal> {
    grow(|| self.quote_kind(datum))
  }

  fn quote_kind(&mut self, datum: &Datum) -> Result<Literal> {
    let mut symbol =
      |name: &str| Literal::Symbol(self.environment.intern(name));

    Ok(match &datum.kind {
      DatumKind::Accessor(name) => {
        Literal::List(vec![symbol("."), symbol(name)])
      }
      DatumKind::Arm { pattern, result } => Literal::List(vec![
        symbol("=>"),
        self.quote(pattern)?,
        self.quote(result)?,
      ]),
      DatumKind::Boolean(value) => Literal::Boolean(*value),
      DatumKind::Ellipsis => symbol("..."),
      DatumKind::Float(value) => Literal::Float(*value),
      DatumKind::Form(items) | DatumKind::List(items) => Literal::List(
        items
          .iter()
          .map(|item| self.quote(item))
          .collect::<Result<Vec<Literal>>>()?,
      ),
      DatumKind::Integer(value) => Literal::Integer(*value),
      DatumKind::Map(items) => {
        Self::distinct_keys(items)?;

        Literal::Map(
          items
            .iter()
            .map(|item| match &item.kind {
              DatumKind::Pair {
                key,
                value: Some(value),
                ..
              } => Ok((Self::key(key), self.quote(value)?)),
              _ => Self::fail(CompileErrorKind::MapEntry, item.span),
            })
            .collect::<Result<Vec<(Literal, Literal)>>>()?,
        )
      }
      DatumKind::Nil => Literal::Nil,
      DatumKind::Pair { key, value, .. } => {
        let head = symbol(":");

        let key = match key {
          Key::Integer(key) => Literal::Integer(*key),
          Key::String(key) => Literal::String(key.clone()),
          Key::Symbol(key) => symbol(&key.text),
        };

        let value = value
          .as_deref()
          .map(|value| self.quote(value))
          .transpose()?;

        Literal::List([head, key].into_iter().chain(value).collect())
      }
      DatumKind::Path { fields, object } => {
        let head = symbol(".");

        let fields = fields
          .iter()
          .map(|field| symbol(field))
          .collect::<Vec<Literal>>();

        let object = self.quote(object)?;

        Literal::List([head, object].into_iter().chain(fields).collect())
      }
      DatumKind::Prefixed { datum, prefix } => {
        let head = symbol(match prefix {
          Prefix::Quasiquote => "quasiquote",
          Prefix::Quote => "quote",
          Prefix::Splice => "unquote-splice",
          Prefix::Unquote => "unquote",
        });

        Literal::List(vec![head, self.quote(datum)?])
      }
      DatumKind::Spread(datum) => {
        Literal::List(vec![symbol("&"), self.quote(datum)?])
      }
      DatumKind::String(segments) => match segments.as_slice() {
        [] => Literal::String(String::new()),
        [Segment::Text(text)] => Literal::String(text.clone()),
        segments => {
          let head = symbol("interpolate");

          let segments = segments
            .iter()
            .map(|segment| match segment {
              Segment::Hole(datum) => self.quote(datum),
              Segment::Text(text) => Ok(Literal::String(text.clone())),
            })
            .collect::<Result<Vec<Literal>>>()?;

          Literal::List(iter::once(head).chain(segments).collect())
        }
      },
      DatumKind::Symbol(name) => symbol(&name.text),
    })
  }
}
