use super::*;

impl Interpreter {
  fn arithmetic(name: &str, left: &Value, right: &Value) -> Result<Value> {
    let (Some(a), Some(b)) = (left.to_float(), right.to_float()) else {
      let value = if left.to_float().is_none() {
        left
      } else {
        right
      };

      return Raised::kind("number", value);
    };

    if name == "/" {
      if b == 0.0 {
        return Raised::error("division by zero");
      }

      return Ok(Value::Float(a / b));
    }

    if let (Value::Integer(a), Value::Integer(b)) = (left, right) {
      let (a, b) = (i128::from(*a), i128::from(*b));

      let value = match name {
        "+" => a + b,
        "-" => a - b,
        _ => a * b,
      };

      return i64::try_from(value)
        .map(Value::Integer)
        .or_else(|_| Raised::error("integer overflow"));
    }

    Ok(Value::Float(match name {
      "+" => a + b,
      "-" => a - b,
      _ => a * b,
    }))
  }

  pub(super) fn builtin(
    &mut self,
    name: &str,
    arguments: &[Value],
  ) -> Result<Value> {
    Ok(match (name, arguments) {
      ("-", [value]) => Self::arithmetic(name, &Value::Integer(0), value)?,
      ("*" | "+" | "-" | "/", [first, second, rest @ ..]) => iter::once(second)
        .chain(rest)
        .try_fold(first.clone(), |total, value| {
          Self::arithmetic(name, &total, value)
        })?,
      ("<" | "<=" | ">" | ">=", values) => {
        for pair in values.windows(2) {
          if !Self::ordered(name, &pair[0], &pair[1])? {
            return Ok(Value::Boolean(false));
          }
        }

        Value::Boolean(true)
      }
      ("=", [left, right]) => Value::Boolean(left.equal(right)),
      ("abs", [value]) => match Self::number(value)? {
        Value::Integer(value) => match value.checked_abs() {
          Some(value) => Value::Integer(value),
          None => return Raised::error("integer overflow"),
        },
        value => Value::Float(value.to_float().unwrap().abs()),
      },
      ("all?" | "any?", [list, test]) => {
        for item in Self::matched(list)? {
          let passes = self.apply(test, vec![item.clone()])?.is_truthy();

          if passes == (name == "any?") {
            return Ok(Value::Boolean(passes));
          }
        }

        Value::Boolean(name == "all?")
      }
      ("append", [left, right]) => {
        let left = Self::spread(left)?;
        let right = Self::spread(right)?;
        self.charge(left.len() + right.len())?;
        Value::List([left, right].concat())
      }
      (
        "boolean?" | "float?" | "function?" | "integer?" | "list?" | "map?"
        | "nil?" | "string?",
        [value],
      ) => Value::Boolean(name.strip_suffix('?') == Some(value.kind())),
      ("ceiling" | "floor" | "round", [value]) => match Self::number(value)? {
        Value::Float(value) => Self::whole(match name {
          "ceiling" => value.ceil(),
          "floor" => value.floor(),
          _ => value.round(),
        })?,
        value => value,
      },
      ("characters", [text]) => {
        Value::texts(Self::text(text)?.chars().map(|c| c.to_string()).collect())
      }
      ("cons", [first, rest]) => {
        let rest = Self::list(rest)?;
        self.charge(rest.len())?;
        Value::List([slice::from_ref(first), rest].concat())
      }
      ("contains?", [collection, item]) => {
        Value::Boolean(match (collection, item) {
          (Value::Map(entries), item) => Value::find(entries, item).is_some(),
          (Value::String(text), Value::String(item)) => text.contains(item),
          (Value::String(_), item) => return Raised::kind("string", item),
          (list, item) => {
            Self::list(list)?.iter().any(|value| value.equal(item))
          }
        })
      }
      ("div" | "mod", [left, right]) => {
        let (left, right) = (Self::integer(left)?, Self::integer(right)?);

        if right == 0 {
          return Raised::error("division by zero");
        }

        let remainder = left.rem_euclid(right);

        let value = if name == "mod" {
          remainder
        } else {
          (left - remainder) / right
        };

        i64::try_from(value)
          .map(Value::Integer)
          .or_else(|_| Raised::error("integer overflow"))?
      }
      ("drop", [list, Value::Integer(count)]) => {
        let list = Self::matched(list)?;
        let count = usize::try_from(*count).unwrap().min(list.len());
        Value::List(list[count..].to_vec())
      }
      ("empty?", [list]) => Value::Boolean(match list {
        Value::Map(entries) => entries.is_empty(),
        Value::String(text) => text.is_empty(),
        list => Self::list(list)?.is_empty(),
      }),
      ("filter", [list, keep]) => {
        let mut kept = Vec::new();

        for item in Self::matched(list)? {
          if self.apply(keep, vec![item.clone()])?.is_truthy() {
            kept.push(item.clone());
          }
        }

        Value::List(kept)
      }
      ("first", [list]) => match Self::list(list)?.first() {
        Some(first) => first.clone(),
        None => return Raised::error("list is empty"),
      },
      ("ends-with?", [text, part]) => {
        Value::Boolean(Self::text(text)?.ends_with(Self::text(part)?))
      }
      ("entries", [map]) => Value::List(
        Self::map(map)?
          .iter()
          .map(|(key, value)| Value::List(vec![key.clone(), value.clone()]))
          .collect(),
      ),
      ("find", [list, test]) => {
        for item in Self::matched(list)? {
          if self.apply(test, vec![item.clone()])?.is_truthy() {
            return Ok(item.clone());
          }
        }

        Value::Nil
      }
      ("fold", [list, start, combine]) => {
        let mut total = start.clone();

        for item in Self::matched(list)? {
          total = self.apply(combine, vec![total, item.clone()])?;
        }

        total
      }
      ("get", [Value::List(_), key, ..]) => {
        return Raised::kind("integer", key);
      }
      ("get", [map, key, default @ ..]) => {
        match (Value::find(Self::map(map)?, key), default) {
          (Some(value), _) => value.clone(),
          (None, [default]) => default.clone(),
          (None, _) => {
            return Raised::error(format!(
              "missing key `{}`",
              Value::shorten(key.text())
            ));
          }
        }
      }
      ("join", [list, separator]) => {
        let text = Self::list(list)?
          .iter()
          .map(Value::text)
          .collect::<Vec<String>>()
          .join(&separator.text());

        self.charge(text.len())?;

        Value::String(text)
      }
      ("keys", [map]) => Value::List(
        Self::map(map)?.iter().map(|(key, _)| key.clone()).collect(),
      ),
      ("lowercase", [text]) => Value::String(Self::text(text)?.to_lowercase()),
      ("length", [value]) => {
        let length = match value {
          Value::Map(entries) => entries.len(),
          Value::String(text) => text.chars().count(),
          value => Self::list(value)?.len(),
        };

        Value::Integer(i64::try_from(length).unwrap())
      }
      ("map", [list, change]) => Value::List(
        Self::matched(list)?
          .iter()
          .map(|item| self.apply(change, vec![item.clone()]))
          .collect::<Result<Vec<Value>>>()?,
      ),
      ("max" | "min", [first, rest @ ..]) => {
        let operator = if name == "max" { ">" } else { "<" };

        let mut best = first.clone();

        for value in rest {
          if Self::ordered(operator, value, &best)? {
            best = value.clone();
          }
        }

        best
      }
      ("number?", [value]) => Value::Boolean(value.to_float().is_some()),
      ("not", [value]) => Value::Boolean(!value.is_truthy()),
      ("parse-number", [text]) => {
        let text = Self::text(text)?;

        let digits = text.trim_start_matches(['+', '-']);

        if let Ok(value) = text.parse::<i64>() {
          Value::Integer(value)
        } else if !digits.is_empty()
          && digits.chars().all(|c| c.is_ascii_digit())
        {
          return Raised::error("integer is out of range");
        } else if let Ok(value) = text.parse::<f64>()
          && text.contains(|c: char| c.is_ascii_digit())
        {
          Value::Float(value)
        } else {
          return Raised::error(format!("`{text}` is not a number"));
        }
      }
      ("print", [value]) => {
        let text = value.text();
        self.charge(text.len())?;
        self.output.push_str(&text);
        self.output.push('\n');
        Value::Nil
      }
      ("put", [map, key, value]) => {
        let mut entries = Self::map(map)?.to_vec();
        Value::insert(&mut entries, key.clone(), value.clone());
        Value::Map(entries)
      }
      ("raise", [value]) => return Err(Raised(value.clone())),
      ("range", [Value::Integer(start), Value::Integer(end)]) => {
        Value::List((*start..*end).map(Value::Integer).collect())
      }
      ("remove", [map, key]) => Value::Map(
        Self::map(map)?
          .iter()
          .filter(|(other, _)| !other.equal(key))
          .cloned()
          .collect(),
      ),
      ("replace", [text, from, to]) => {
        let text =
          Self::text(text)?.replace(Self::text(from)?, Self::text(to)?);

        self.charge(text.len())?;

        Value::String(text)
      }
      ("rest", [list]) => match Self::list(list)?.split_first() {
        Some((_, rest)) => Value::List(rest.to_vec()),
        None => return Raised::error("list is empty"),
      },
      ("reverse", [list]) => {
        Value::List(Self::matched(list)?.iter().rev().cloned().collect())
      }
      ("slice", [text, Value::Integer(start), Value::Integer(end)]) => {
        let text = Self::text(text)?;

        let length = text.chars().count();

        let (from, to) = (
          usize::try_from(*start).unwrap(),
          usize::try_from(*end).unwrap(),
        );

        if from > to || to > length {
          return Raised::error(format!(
            "slice from {start} to {end} is out of range for length {length}"
          ));
        }

        Value::String(text.chars().skip(from).take(to - from).collect())
      }
      ("sort", [list]) => {
        let items = Self::matched(list)?;

        Self::sort_by(items.to_vec(), items)?
      }
      ("sort-by", [list, key]) => {
        let items = Self::matched(list)?;

        let keys = items
          .iter()
          .map(|item| self.apply(key, vec![item.clone()]))
          .collect::<Result<Vec<Value>>>()?;

        Self::sort_by(keys, items)?
      }
      ("split", [text, separator]) => Value::texts(
        Self::text(text)?
          .split(Self::text(separator)?)
          .map(String::from)
          .collect(),
      ),
      ("sqrt", [value]) => {
        Value::Float(Self::number(value)?.to_float().unwrap().sqrt())
      }
      ("starts-with?", [text, part]) => {
        Value::Boolean(Self::text(text)?.starts_with(Self::text(part)?))
      }
      ("string", values) => {
        let text = values.iter().map(Value::text).collect::<String>();
        self.charge(text.len())?;
        Value::String(text)
      }
      ("take", [list, Value::Integer(count)]) => {
        let list = Self::matched(list)?;
        let count = usize::try_from(*count).unwrap().min(list.len());
        Value::List(list[..count].to_vec())
      }
      ("trim", [text]) => Value::String(Self::text(text)?.trim().into()),
      ("uppercase", [text]) => Value::String(Self::text(text)?.to_uppercase()),
      ("words", [text]) => Value::texts(
        Self::text(text)?
          .split_whitespace()
          .map(String::from)
          .collect(),
      ),
      ("zip", [left, right]) => Value::List(
        Self::matched(left)?
          .iter()
          .zip(Self::matched(right)?)
          .map(|(left, right)| Value::List(vec![left.clone(), right.clone()]))
          .collect(),
      ),
      ("values", [map]) => Value::List(
        Self::map(map)?
          .iter()
          .map(|(_, value)| value.clone())
          .collect(),
      ),
      _ => unreachable!("`{name}` is never called with {arguments:?}"),
    })
  }

  fn integer(value: &Value) -> Result<i128> {
    match value {
      Value::Integer(value) => Ok(i128::from(*value)),
      value => Raised::kind("integer", value),
    }
  }

  pub(super) fn list(value: &Value) -> Result<&[Value]> {
    match value {
      Value::List(items) => Ok(items),
      value => Raised::kind("list", value),
    }
  }

  pub(super) fn map(value: &Value) -> Result<&[(Value, Value)]> {
    match value {
      Value::Map(entries) => Ok(entries),
      value => Raised::kind("map", value),
    }
  }

  fn matched(value: &Value) -> Result<&[Value]> {
    match value {
      Value::List(items) => Ok(items),
      value => Raised::mismatch(value),
    }
  }

  fn number(value: &Value) -> Result<Value> {
    if value.to_float().is_some() {
      Ok(value.clone())
    } else {
      Raised::kind("number", value)
    }
  }

  fn ordered(name: &str, left: &Value, right: &Value) -> Result<bool> {
    let ordering =
      if let (Value::String(left), Value::String(right)) = (left, right) {
        Some(left.cmp(right))
      } else {
        if let Some(value) = [left, right]
          .into_iter()
          .find(|value| value.to_float().is_none())
        {
          return Raised::kind("number", value);
        }

        left.compare(right)
      };

    Ok(ordering.is_some_and(|ordering| match name {
      "<" => ordering.is_lt(),
      "<=" => ordering.is_le(),
      ">" => ordering.is_gt(),
      _ => ordering.is_ge(),
    }))
  }

  fn sort(entries: &[(Value, Value)]) -> Result<Vec<(Value, Value)>> {
    if entries.len() < 2 {
      return Ok(entries.to_vec());
    }

    let (left, right) = entries.split_at(entries.len() / 2);

    let (left, right) = (Self::sort(left)?, Self::sort(right)?);

    let (mut left, mut right) = (left.as_slice(), right.as_slice());

    let mut merged = Vec::new();

    while let ([a, left_rest @ ..], [b, right_rest @ ..]) = (left, right) {
      if Self::ordered("<", &b.0, &a.0)? {
        merged.push(b.clone());
        right = right_rest;
      } else {
        merged.push(a.clone());
        left = left_rest;
      }
    }

    Ok([&merged, left, right].concat())
  }

  fn sort_by(keys: Vec<Value>, items: &[Value]) -> Result<Value> {
    let entries = keys
      .into_iter()
      .zip(items.iter().cloned())
      .collect::<Vec<(Value, Value)>>();

    Ok(Value::List(
      Self::sort(&entries)?
        .into_iter()
        .map(|(_, item)| item)
        .collect(),
    ))
  }

  pub(super) fn spread(value: &Value) -> Result<&[Value]> {
    match value {
      Value::List(items) => Ok(items),
      Value::Map(_) => Raised::error("maps can't be spread into lists"),
      value => Raised::error(format!(
        "only lists and maps can be spread, found {}",
        value.kind()
      )),
    }
  }

  fn text(value: &Value) -> Result<&str> {
    match value {
      Value::String(text) => Ok(text),
      value => Raised::kind("string", value),
    }
  }

  #[expect(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
  fn whole(value: f64) -> Result<Value> {
    if (i64::MIN as f64..-(i64::MIN as f64)).contains(&value) {
      Ok(Value::Integer(value as i64))
    } else {
      Raised::error("integer overflow")
    }
  }
}
