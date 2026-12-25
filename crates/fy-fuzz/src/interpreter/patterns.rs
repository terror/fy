use super::*;

impl Interpreter {
  pub(super) fn pattern(
    &mut self,
    pattern: &Datum,
    value: &Value,
    frame: &Rc<Frame>,
  ) -> Result<bool> {
    Ok(match (&pattern.kind, value) {
      (DatumKind::Form(items), value) => match Self::symbol(&items[0]) {
        name @ ("Error" | "Point") => match value {
          Value::Instance(structure, fields) if structure.name == name => {
            for (index, item) in items[1..].iter().enumerate() {
              let matches = match &item.kind {
                DatumKind::Pair {
                  key: Key::Symbol(name),
                  value: Some(pattern),
                  ..
                } => {
                  let index = structure.position(&name.text)?;

                  self.pattern(pattern, &fields[index], frame)?
                }
                _ => self.pattern(item, &fields[index], frame)?,
              };

              if !matches {
                return Ok(false);
              }
            }

            true
          }
          _ => false,
        },
        "or" => {
          for item in &items[1..] {
            if self.pattern(item, value, frame)? {
              return Ok(true);
            }
          }

          false
        }
        _ => {
          self.pattern(&items[1], value, frame)?
            && self.evaluate(&items[2], frame)?.is_truthy()
        }
      },
      (DatumKind::Boolean(expected), value) => {
        Value::Boolean(*expected).equal(value)
      }
      (DatumKind::Float(expected), value) => {
        Value::Float(*expected).equal(value)
      }
      (DatumKind::Integer(expected), value) => {
        Value::Integer(*expected).equal(value)
      }
      (DatumKind::List(patterns), Value::List(items)) => {
        let (patterns, rest) = match patterns.split_last() {
          Some((
            Datum {
              kind: DatumKind::Spread(rest),
              ..
            },
            patterns,
          )) => (patterns, Some(rest)),
          _ => (patterns.as_slice(), None),
        };

        if items.len() < patterns.len()
          || (rest.is_none() && items.len() > patterns.len())
        {
          return Ok(false);
        }

        let (items, tail) = items.split_at(patterns.len());

        for (pattern, item) in patterns.iter().zip(items) {
          if !self.pattern(pattern, item, frame)? {
            return Ok(false);
          }
        }

        match rest {
          Some(rest) => {
            self.pattern(rest, &Value::List(tail.to_vec()), frame)?
          }
          None => true,
        }
      }
      (DatumKind::Map(patterns), Value::Map(entries)) => {
        for item in patterns {
          let DatumKind::Pair {
            key: Key::Symbol(name),
            value: Some(pattern),
            ..
          } = &item.kind
          else {
            unreachable!("{item} is never generated");
          };

          let Some(value) =
            Value::find(entries, &Value::String(name.text.clone()))
          else {
            return Ok(false);
          };

          if !self.pattern(pattern, value, frame)? {
            return Ok(false);
          }
        }

        true
      }
      (DatumKind::Nil, value) => matches!(value, Value::Nil),
      (DatumKind::String(segments), Value::String(text)) => {
        match segments.as_slice() {
          [] => text.is_empty(),
          [Segment::Text(expected)] => text == expected,
          segments => unreachable!("{segments:?} is never generated"),
        }
      }
      (DatumKind::Symbol(name), value) => {
        if *name != *"_" {
          frame.define(&name.text, value.clone());
        }

        true
      }
      _ => false,
    })
  }
}
