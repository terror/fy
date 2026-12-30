use super::*;

pub(crate) struct Interpreter {
  depth: usize,
  frames: Vec<Weak<Frame>>,
  output: String,
  steps: usize,
}

impl Interpreter {
  pub(crate) const BUILTINS: [&'static str; 71] = [
    "*",
    "+",
    "-",
    "/",
    "<",
    "<=",
    "=",
    ">",
    ">=",
    "abs",
    "all?",
    "any?",
    "append",
    "boolean?",
    "ceiling",
    "characters",
    "cons",
    "contains?",
    "div",
    "drop",
    "empty?",
    "ends-with?",
    "entries",
    "error",
    "filter",
    "find",
    "first",
    "float?",
    "floor",
    "fold",
    "function?",
    "get",
    "integer?",
    "join",
    "keys",
    "length",
    "list?",
    "lowercase",
    "map",
    "map?",
    "max",
    "min",
    "mod",
    "nil?",
    "not",
    "number?",
    "parse-number",
    "print",
    "put",
    "raise",
    "range",
    "remove",
    "replace",
    "rest",
    "reverse",
    "round",
    "slice",
    "sort",
    "sort-by",
    "split",
    "sqrt",
    "starts-with?",
    "string",
    "string?",
    "symbol?",
    "take",
    "trim",
    "uppercase",
    "values",
    "words",
    "zip",
  ];
  const LIMIT: usize = 100_000;
  const MAX_DEPTH: usize = 200;
  const RED_ZONE: usize = 1 << 18;
  const STACK: usize = 1 << 21;

  fn apply(
    &mut self,
    function: &Value,
    arguments: Vec<Value>,
  ) -> Result<Value> {
    self.apply_with(function, arguments, Vec::new())
  }

  fn apply_with(
    &mut self,
    function: &Value,
    arguments: Vec<Value>,
    labels: Vec<(String, Value)>,
  ) -> Result<Value> {
    self.charge(1)?;

    match function {
      Value::Constructor(structure) => {
        return self.construct(structure, arguments, labels);
      }
      Value::Function(closure) => {
        let frame = self.enter(closure, arguments, labels)?;

        return self.body(&closure.body, &frame);
      }
      _ => {}
    }

    if let Value::Instance(structure, fields) = function
      && fields.is_empty()
    {
      return Raised::error(format!(
        "`{}` has no fields, write it without parentheses",
        structure.name
      ));
    }

    if function.kind() != "function" {
      return Raised::kind("function", function);
    }

    if let Some((label, _)) = labels.first() {
      return Raised::error(match function {
        Value::Builtin(name) if matches!(name.as_str(), "max" | "min") => {
          format!("`{name}` takes no `{label}:`")
        }
        _ => {
          format!(
            "built-in and host functions take no labels, found `{label}:`"
          )
        }
      });
    }

    match (function, arguments.as_slice()) {
      (Value::Accessor(name), [value]) => Self::member(value, name),
      (Value::Builtin(name), arguments) => self.builtin(name, arguments),
      (Value::Predicate(structure), [value]) => Ok(Value::Boolean(matches!(
        value,
        Value::Instance(other, _) if Rc::ptr_eq(structure, other)
      ))),
      _ => unreachable!("{function:?} is never called with {arguments:?}"),
    }
  }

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

  fn bind(
    name: &str,
    names: &[Option<&str>],
    rest: bool,
    labels: &[&str],
    arguments: Vec<Value>,
    given: Vec<(String, Value)>,
  ) -> Result<Bound> {
    let (actual, expected) = (arguments.len(), names.len());

    let noun = if expected == 1 {
      "argument"
    } else {
      "arguments"
    };

    let least = if rest { "at least " } else { "" };

    let count = || {
      Raised::error(format!(
        "expected {least}{expected} {noun}, found {actual}"
      ))
    };

    if actual > expected && !rest {
      return count();
    }

    let mut arguments = arguments.into_iter();

    let mut slots = (0..expected)
      .map(|_| arguments.next())
      .chain(labels.iter().map(|_| None))
      .collect::<Vec<Option<Value>>>();

    for (label, value) in given {
      let position = labels
        .iter()
        .position(|other| **other == label)
        .map(|index| expected + index)
        .or_else(|| names.iter().position(|other| *other == Some(&label)));

      let Some(index) = position else {
        return Raised::error(format!("`{name}` takes no `{label}:`"));
      };

      if slots[index].is_some() {
        return Raised::error(format!("`{label}:` is given more than once"));
      }

      slots[index] = Some(value);
    }

    let labels = slots.split_off(expected);

    if let Some(index) = slots.iter().position(Option::is_none) {
      return match names[index] {
        Some(name) if actual == 0 => {
          Raised::error(format!("missing `{name}:`"))
        }
        _ => count(),
      };
    }

    Ok(Bound {
      labels,
      positional: slots.into_iter().flatten().collect(),
      rest: arguments.collect(),
    })
  }

  fn body(&mut self, data: &[Datum], frame: &Rc<Frame>) -> Result<Value> {
    if self.depth == Self::MAX_DEPTH {
      self.charge(Self::LIMIT + 1)?;
    }

    self.depth += 1;

    let value = stacker::maybe_grow(Self::RED_ZONE, Self::STACK, || {
      self.sequence(data, &Frame::child(frame))
    });

    self.depth -= 1;

    value
  }

  fn builtin(&mut self, name: &str, arguments: &[Value]) -> Result<Value> {
    if let ("=" | "contains?" | "get" | "put" | "remove", [_, value, ..]) =
      (name, arguments)
      && value.is_nested_nan()
    {
      self.charge(Self::LIMIT + 1)?;
    }

    Ok(match (name, arguments) {
      ("+", []) => Value::Integer(0),
      ("*", []) => Value::Integer(1),
      ("+" | "-", [value]) => {
        Self::arithmetic(name, &Value::Integer(0), value)?
      }
      ("*" | "/", [value]) => {
        Self::arithmetic(name, &Value::Integer(1), value)?
      }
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
        | "nil?" | "string?" | "symbol?",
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
      ("get", [collection, key, default @ ..]) => {
        let value = match collection {
          Value::List(items) => usize::try_from(Self::integer(key)?)
            .ok()
            .and_then(|index| items.get(index)),
          map => Value::find(Self::map(map)?, key),
        };

        match (value, default) {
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
        let texts = Self::list(list)?
          .iter()
          .map(Value::text)
          .collect::<Vec<String>>();

        let separator = separator.text();

        self.charge(
          texts.iter().map(String::len).sum::<usize>()
            + texts.len() * separator.len(),
        )?;

        Value::String(texts.join(&separator))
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
      ("max" | "min", []) => {
        return Raised::error("expected at least 1 argument, found 0");
      }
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
          return Raised::error("number is out of range");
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
        let (text, from, to) =
          (Self::text(text)?, Self::text(from)?, Self::text(to)?);

        self.charge(text.len() + text.matches(from).count() * to.len())?;

        Value::String(text.replace(from, to))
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

  fn call(&mut self, items: &[Datum], frame: &Rc<Frame>) -> Result<Value> {
    let (function, arguments) = items.split_first().unwrap();

    let function = self.evaluate(function, frame)?;

    let mut values = Vec::new();

    for argument in arguments {
      values.push(match &argument.kind {
        DatumKind::Pair {
          value: Some(value), ..
        }
        | DatumKind::Spread(value) => self.evaluate(value, frame)?,
        _ => self.evaluate(argument, frame)?,
      });
    }

    let mut positional = Vec::new();

    let mut labels = Vec::new();

    for (argument, value) in arguments.iter().zip(values) {
      match (&argument.kind, value) {
        (DatumKind::Pair { key, .. }, value) => {
          labels.push((Self::key(key).text(), value));
        }
        (DatumKind::Spread(_), Value::List(items)) => positional.extend(items),
        (DatumKind::Spread(_), Value::Map(entries)) => {
          for (key, value) in entries {
            labels.push((Self::text(&key)?.into(), value));
          }
        }
        (DatumKind::Spread(_), value) => return Self::unspreadable(&value),
        (_, value) => positional.push(value),
      }
    }

    self.apply_with(&function, positional, labels)
  }

  fn charge(&mut self, steps: usize) -> Result {
    self.steps += steps;

    if self.steps > Self::LIMIT {
      Err(Raised(Value::Nil))
    } else {
      Ok(())
    }
  }

  fn closure(&mut self, closure: Closure) -> Value {
    self.frames.push(Rc::downgrade(&closure.frame));

    Value::Function(Rc::new(closure))
  }

  fn collect(&mut self, items: Vec<(bool, Value)>) -> Result<Value> {
    let mut values = Vec::new();

    for (spread, value) in items {
      if spread {
        values.extend_from_slice(Self::spread(&value)?);
      } else {
        values.push(value);
      }
    }

    self.charge(values.len())?;

    Ok(Value::List(values))
  }

  fn construct(
    &mut self,
    structure: &Rc<Structure>,
    arguments: Vec<Value>,
    labels: Vec<(String, Value)>,
  ) -> Result<Value> {
    let names = structure
      .fields
      .iter()
      .map(String::as_str)
      .collect::<Vec<&str>>();

    let (positional, labelled) = names.split_at(structure.positional());

    let positional = positional
      .iter()
      .copied()
      .map(Some)
      .collect::<Vec<Option<&str>>>();

    let Bound {
      labels,
      positional: mut fields,
      ..
    } = Self::bind(
      &structure.name,
      &positional,
      false,
      labelled,
      arguments,
      labels,
    )?;

    for (datum, value) in structure.labels.iter().zip(labels) {
      fields.push(self.fallback(datum, value, &structure.frame)?);
    }

    Ok(Value::Instance(structure.clone(), fields))
  }

  fn destructure(
    &mut self,
    pattern: &Datum,
    value: &Value,
    frame: &Rc<Frame>,
  ) -> Result {
    if self.pattern(pattern, value, frame)? {
      Ok(())
    } else {
      Raised::mismatch(value)
    }
  }

  fn enter(
    &mut self,
    closure: &Closure,
    arguments: Vec<Value>,
    given: Vec<(String, Value)>,
  ) -> Result<Rc<Frame>> {
    let mut positional = Vec::new();

    let mut rest = None;

    let mut labels = Vec::new();

    for parameter in &closure.parameters {
      match &parameter.kind {
        DatumKind::Pair {
          key: Key::Symbol(name),
          ..
        } => labels.push((name.text.as_str(), parameter)),
        DatumKind::Spread(pattern) => rest = Some(pattern),
        _ => positional.push(parameter),
      }
    }

    let bound = Self::bind(
      &closure.name,
      &vec![None; positional.len()],
      rest.is_some(),
      &labels.iter().map(|(name, _)| *name).collect::<Vec<&str>>(),
      arguments,
      given,
    )?;

    let frame = Frame::child(&closure.frame);

    for (parameter, value) in positional.into_iter().zip(bound.positional) {
      self.destructure(parameter, &value, &frame)?;
    }

    if let Some(rest) = rest {
      self.destructure(rest, &Value::List(bound.rest), &frame)?;
    }

    for ((name, datum), value) in labels.into_iter().zip(bound.labels) {
      let value = self.fallback(datum, value, &frame)?;

      frame.define(name, value);
    }

    Ok(frame)
  }

  fn evaluate(&mut self, datum: &Datum, frame: &Rc<Frame>) -> Result<Value> {
    self.charge(1)?;

    Ok(match &datum.kind {
      DatumKind::Accessor(name) => Value::Accessor(name.clone()),
      DatumKind::Boolean(value) => Value::Boolean(*value),
      DatumKind::Float(value) => Value::Float(*value),
      DatumKind::Form(items) => self.form(items, frame)?,
      DatumKind::Integer(value) => Value::Integer(*value),
      DatumKind::List(items) => {
        let mut values = Vec::new();

        for item in items {
          values.push(match &item.kind {
            DatumKind::Spread(datum) => (true, self.evaluate(datum, frame)?),
            _ => (false, self.evaluate(item, frame)?),
          });
        }

        self.collect(values)?
      }
      DatumKind::Map(items) => self.map_literal(Vec::new(), items, frame)?,
      DatumKind::Nil => Value::Nil,
      DatumKind::Path { fields, object } => {
        let mut value = self.evaluate(object, frame)?;

        for field in fields {
          value = Self::member(&value, field)?;
        }

        value
      }
      DatumKind::Prefixed { datum, prefix } => {
        self.quote(datum, *prefix == Prefix::Quasiquote, frame)?
      }
      DatumKind::String(segments) => {
        let mut text = String::new();

        for segment in segments {
          match segment {
            Segment::Hole(datum) => {
              text.push_str(&self.evaluate(datum, frame)?.text());
            }
            Segment::Text(segment) => text.push_str(segment),
          }
        }

        self.charge(text.len())?;

        Value::String(text)
      }
      DatumKind::Symbol(name) => match frame.get(&name.text) {
        Some(value) => {
          self.charge(value.size() / 8)?;
          value
        }
        None if Self::BUILTINS.contains(&name.text.as_str()) => {
          Value::Builtin(name.to_string())
        }
        None => unreachable!("`{name}` is always defined"),
      },
      kind => unreachable!("{kind:?} is never generated"),
    })
  }

  fn fallback(
    &mut self,
    datum: &Datum,
    value: Option<Value>,
    frame: &Rc<Frame>,
  ) -> Result<Value> {
    match (&datum.kind, value) {
      (_, Some(value)) => Ok(value),
      (
        DatumKind::Pair {
          value: Some(default),
          ..
        },
        None,
      ) => self.evaluate(default, frame),
      (DatumKind::Pair { key, .. }, None) => {
        Raised::error(format!("missing `{}:`", Self::key(key).text()))
      }
      (_, None) => unreachable!("{datum} is not a label"),
    }
  }

  fn form(&mut self, items: &[Datum], frame: &Rc<Frame>) -> Result<Value> {
    let (head, rest) = items.split_first().unwrap();

    let DatumKind::Symbol(name) = &head.kind else {
      return self.call(items, frame);
    };

    Ok(match (name.text.as_str(), rest) {
      ("and", [left, right]) => {
        let value = self.evaluate(left, frame)?;

        if value.is_truthy() {
          self.evaluate(right, frame)?
        } else {
          value
        }
      }
      ("begin", body) => self.body(body, frame)?,
      ("cond", arms) => {
        for arm in arms {
          let DatumKind::Arm { pattern, result } = &arm.kind else {
            unreachable!("conditions only contain arms");
          };

          if matches!(&pattern.kind, DatumKind::Symbol(name) if name.text == "else")
            || self.evaluate(pattern, frame)?.is_truthy()
          {
            return self.evaluate(result, frame);
          }
        }

        unreachable!("conditions end with `else`");
      }
      ("define", [target, body @ ..]) => {
        if let DatumKind::Form(items) = &target.kind {
          frame.define(
            Self::symbol(&items[0]),
            self.closure(Closure {
              body: body.to_vec(),
              frame: frame.clone(),
              name: Self::symbol(&items[0]).into(),
              parameters: items[1..].to_vec(),
            }),
          );
        } else {
          let value = match &body[0].kind {
            DatumKind::Form(items) if matches!(&items[0].kind, DatumKind::Symbol(name) if name.text == "fn") =>
            {
              let name = match &target.kind {
                DatumKind::Symbol(name) => &name.text,
                _ => "",
              };

              self.lambda(name, &items[1], &items[2..], frame)
            }
            _ => self.evaluate(&body[0], frame)?,
          };

          self.destructure(target, &value, frame)?;
        }

        Value::Nil
      }
      ("define-once", [target, value]) => {
        let value = self.evaluate(value, frame)?;
        frame.define(Self::symbol(target), value);
        Value::Nil
      }
      ("fn", [parameters, body @ ..]) => {
        self.lambda("", parameters, body, frame)
      }
      ("for", [binding, body @ ..]) => {
        let [pattern, list] = Self::items(binding) else {
          unreachable!("loops have one binding");
        };

        let list = self.evaluate(list, frame)?;

        for item in Self::list(&list)? {
          let frame = Frame::child(frame);
          self.destructure(pattern, item, &frame)?;
          self.body(body, &frame)?;
        }

        Value::Nil
      }
      ("if", [test, then, otherwise]) => {
        if self.evaluate(test, frame)?.is_truthy() {
          self.evaluate(then, frame)?
        } else {
          self.evaluate(otherwise, frame)?
        }
      }
      ("let", [bindings, body @ ..]) => self.let_form(bindings, body, frame)?,
      ("match", [value, arms @ ..]) => {
        let value = self.evaluate(value, frame)?;

        match self.select(&value, arms, frame)? {
          Some(value) => value,
          None => {
            return Raised::mismatch(&value);
          }
        }
      }
      ("or", [left, right]) => {
        let value = self.evaluate(left, frame)?;

        if value.is_truthy() {
          value
        } else {
          self.evaluate(right, frame)?
        }
      }
      ("set!", [target, value]) => {
        let value = self.evaluate(value, frame)?;
        frame.assign(Self::symbol(target), value);
        Value::Nil
      }
      ("struct", [name, fields @ ..]) => {
        let structure = self.structure(Self::symbol(name), fields, frame);

        frame.define(&format!("{name}?"), Value::Predicate(structure.clone()));

        let value = if structure.fields.is_empty() {
          Value::Instance(structure, Vec::new())
        } else {
          Value::Constructor(structure)
        };

        frame.define(Self::symbol(name), value);

        Value::Nil
      }
      ("try", clauses) => self.try_form(clauses, frame)?,
      ("update!", [target, function]) => {
        let function = self.evaluate(function, frame)?;
        let value = self.evaluate(target, frame)?;
        let value = self.apply(&function, vec![value])?;
        frame.assign(Self::symbol(target), value);
        Value::Nil
      }
      ("while", [test, body @ ..]) => {
        while self.evaluate(test, frame)?.is_truthy() {
          self.body(body, frame)?;
        }

        Value::Nil
      }
      ("->", [value, steps @ ..]) => {
        let datum = steps.iter().fold(value.clone(), |value, step| {
          let items = match &step.kind {
            DatumKind::Form(items) => {
              [&items[..1], &[value], &items[1..]].concat()
            }
            _ => vec![step.clone(), value],
          };

          Datum {
            kind: DatumKind::Form(items),
            span: step.span,
          }
        });

        self.evaluate(&datum, frame)?
      }
      ("unless" | "when", [test, body @ ..]) => {
        if self.evaluate(test, frame)?.is_truthy() == (name == "when") {
          self.body(body, frame)?
        } else {
          Value::Nil
        }
      }
      ("with", [object, entries @ ..]) => {
        match self.evaluate(object, frame)? {
          Value::Instance(structure, mut fields) => {
            let Value::Map(changes) =
              self.map_literal(Vec::new(), entries, frame)?
            else {
              unreachable!("map literals are maps");
            };

            for (key, value) in changes {
              fields[structure.position(&key.text())?] = value;
            }

            Value::Instance(structure, fields)
          }
          Value::Map(map) => self.map_literal(map, entries, frame)?,
          value => {
            self.map_literal(Vec::new(), entries, frame)?;

            return Raised::error(format!(
              "`with` changes structs and maps, found {}",
              value.kind()
            ));
          }
        }
      }
      _ => self.call(items, frame)?,
    })
  }

  fn integer(value: &Value) -> Result<i128> {
    match value {
      Value::Integer(value) => Ok(i128::from(*value)),
      value => Raised::kind("integer", value),
    }
  }

  fn items(datum: &Datum) -> &[Datum] {
    match &datum.kind {
      DatumKind::Form(items) => items,
      kind => unreachable!("{kind:?} is not a form"),
    }
  }

  fn key(key: &Key) -> Value {
    match key {
      Key::Integer(key) => Value::Integer(*key),
      Key::String(key) => Value::String(key.clone()),
      Key::Symbol(key) => Value::String(key.text.clone()),
    }
  }

  fn lambda(
    &mut self,
    name: &str,
    parameters: &Datum,
    body: &[Datum],
    frame: &Rc<Frame>,
  ) -> Value {
    self.closure(Closure {
      body: body.to_vec(),
      frame: frame.clone(),
      name: name.into(),
      parameters: Self::items(parameters).to_vec(),
    })
  }

  fn let_form(
    &mut self,
    bindings: &Datum,
    body: &[Datum],
    frame: &Rc<Frame>,
  ) -> Result<Value> {
    let frame = Frame::child(frame);

    let (name, bindings, body) = match &bindings.kind {
      DatumKind::Symbol(name) => (Some(name), &body[0], &body[1..]),
      _ => (None, bindings, body),
    };

    let bindings = Self::items(bindings);

    let (names, values) = bindings
      .chunks(2)
      .map(|binding| (binding[0].clone(), &binding[1]))
      .unzip::<Datum, &Datum, Vec<Datum>, Vec<&Datum>>();

    let values = values
      .into_iter()
      .map(|value| self.evaluate(value, &frame))
      .collect::<Result<Vec<Value>>>()?;

    let function = self.closure(Closure {
      body: body.to_vec(),
      frame: frame.clone(),
      name: name.map_or_else(String::new, ToString::to_string),
      parameters: names,
    });

    if let Some(name) = name {
      frame.define(&name.text, function.clone());
    }

    self.apply(&function, values)
  }

  fn list(value: &Value) -> Result<&[Value]> {
    match value {
      Value::List(items) => Ok(items),
      value => Raised::kind("list", value),
    }
  }

  fn map(value: &Value) -> Result<&[(Value, Value)]> {
    match value {
      Value::Map(entries) => Ok(entries),
      value => Raised::kind("map", value),
    }
  }

  fn map_literal(
    &mut self,
    mut map: Vec<(Value, Value)>,
    items: &[Datum],
    frame: &Rc<Frame>,
  ) -> Result<Value> {
    let mut entries = Vec::new();

    for item in items {
      match &item.kind {
        DatumKind::Pair {
          key,
          value: Some(value),
          ..
        } => entries.push((Some(Self::key(key)), self.evaluate(value, frame)?)),
        DatumKind::Spread(datum) => {
          entries.push((None, self.evaluate(datum, frame)?));
        }
        kind => unreachable!("{kind:?} is never generated"),
      }
    }

    for (key, value) in entries {
      if let Some(key) = key {
        Value::insert(&mut map, key, value);
      } else {
        for (key, value) in Self::map(&value)? {
          Value::insert(&mut map, key.clone(), value.clone());
        }
      }
    }

    Ok(Value::Map(map))
  }

  fn matched(value: &Value) -> Result<&[Value]> {
    match value {
      Value::List(items) => Ok(items),
      value => Raised::mismatch(value),
    }
  }

  fn member(value: &Value, name: &str) -> Result<Value> {
    match value {
      Value::Instance(structure, fields) => {
        Ok(fields[structure.position(name)?].clone())
      }
      Value::Map(entries) => {
        match Value::find(entries, &Value::String(name.into())) {
          Some(value) => Ok(value.clone()),
          None => Raised::error(format!("missing key `{name}`")),
        }
      }
      value => Raised::error(format!("{} has no field `{name}`", value.kind())),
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

  fn pattern(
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
      (DatumKind::Map(patterns), Value::Instance(structure, fields)) => {
        let is_open = patterns
          .iter()
          .any(|item| matches!(item.kind, DatumKind::Spread(_)));

        let entries = structure
          .fields
          .iter()
          .map(|name| Value::String(name.clone()))
          .zip(fields.iter().cloned())
          .collect::<Vec<(Value, Value)>>();

        !is_open && self.pattern(pattern, &Value::Map(entries), frame)?
      }
      (DatumKind::Map(patterns), Value::Map(entries)) => {
        let mut others = entries.clone();

        for item in patterns {
          let (key, pattern) = match &item.kind {
            DatumKind::Pair { key, value, .. } => (key, value),
            DatumKind::Spread(rest) => {
              return self.pattern(rest, &Value::Map(others), frame);
            }
            _ => unreachable!("{item} is never generated"),
          };

          let name = Self::key(key);

          let Some(value) = Value::find(entries, &name) else {
            return Ok(false);
          };

          others.retain(|(other, _)| !other.equal(&name));

          let Some(pattern) = pattern else {
            frame.define(&name.text(), value.clone());
            continue;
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
      (DatumKind::Symbol(name), value) if name.text == "Unit" => {
        matches!(
          value,
          Value::Instance(structure, _) if structure.name == "Unit"
        )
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

  fn quote(
    &mut self,
    datum: &Datum,
    quasi: bool,
    frame: &Rc<Frame>,
  ) -> Result<Value> {
    Ok(match &datum.kind {
      DatumKind::Form(items) | DatumKind::List(items) => {
        let mut values = Vec::new();

        for item in items {
          values.push(match &item.kind {
            DatumKind::Prefixed {
              datum,
              prefix: Prefix::Splice,
            } if quasi => (true, self.evaluate(datum, frame)?),
            _ => (false, self.quote(item, quasi, frame)?),
          });
        }

        self.collect(values)?
      }
      DatumKind::Prefixed {
        datum,
        prefix: Prefix::Unquote,
      } if quasi => self.evaluate(datum, frame)?,
      DatumKind::Symbol(name) => Value::Symbol(name.text.clone()),
      _ => self.evaluate(datum, frame)?,
    })
  }

  pub(crate) fn run(data: &[Datum]) -> Option<(Result<Value, String>, String)> {
    let mut interpreter = Self {
      depth: 0,
      frames: Vec::new(),
      output: String::new(),
      steps: 0,
    };

    let result = interpreter.sequence(data, &Rc::default());

    for frame in interpreter.frames.iter().filter_map(Weak::upgrade) {
      frame.clear();
    }

    (interpreter.steps <= Self::LIMIT).then_some((
      result.map_err(|raised| raised.message()),
      interpreter.output,
    ))
  }

  fn select(
    &mut self,
    value: &Value,
    arms: &[Datum],
    frame: &Rc<Frame>,
  ) -> Result<Option<Value>> {
    for arm in arms {
      let DatumKind::Arm { pattern, result } = &arm.kind else {
        unreachable!("matches only contain arms");
      };

      let frame = Frame::child(frame);

      if self.pattern(pattern, value, &frame)? {
        return self.evaluate(result, &frame).map(Some);
      }
    }

    Ok(None)
  }

  fn sequence(&mut self, data: &[Datum], frame: &Rc<Frame>) -> Result<Value> {
    let mut value = Value::Nil;

    for datum in data {
      value = self.evaluate(datum, frame)?;
    }

    Ok(value)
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

  fn spread(value: &Value) -> Result<&[Value]> {
    match value {
      Value::List(items) => Ok(items),
      Value::Map(_) => Raised::error("maps can't be spread into lists"),
      value => Self::unspreadable(value),
    }
  }

  fn structure(
    &mut self,
    name: &str,
    fields: &[Datum],
    frame: &Rc<Frame>,
  ) -> Rc<Structure> {
    self.frames.push(Rc::downgrade(frame));

    Rc::new(Structure {
      fields: fields
        .iter()
        .map(|field| match &field.kind {
          DatumKind::Pair {
            key: Key::Symbol(name),
            ..
          } => name.text.clone(),
          _ => Self::symbol(field).into(),
        })
        .collect(),
      frame: frame.clone(),
      labels: fields
        .iter()
        .filter(|field| matches!(field.kind, DatumKind::Pair { .. }))
        .cloned()
        .collect(),
      name: name.into(),
    })
  }

  fn symbol(datum: &Datum) -> &str {
    match &datum.kind {
      DatumKind::Symbol(name) => &name.text,
      kind => unreachable!("{kind:?} is not a symbol"),
    }
  }

  fn text(value: &Value) -> Result<&str> {
    match value {
      Value::String(text) => Ok(text),
      value => Raised::kind("string", value),
    }
  }

  fn try_form(
    &mut self,
    clauses: &[Datum],
    frame: &Rc<Frame>,
  ) -> Result<Value> {
    let clause = |datum: &Datum, name: &str| match &datum.kind {
      DatumKind::Form(items)
        if items[0].kind == DatumKind::Symbol(name.into()) =>
      {
        Some(items[1..].to_vec())
      }
      _ => None,
    };

    let finally = clause(clauses.last().unwrap(), "finally");

    let clauses = &clauses[..clauses.len() - usize::from(finally.is_some())];

    let (catch, body) = clauses.split_last().unwrap();

    let arms = clause(catch, "catch").unwrap();

    let mut result = self.body(body, frame);

    if let Err(raised) = &result
      && self.steps <= Self::LIMIT
    {
      let value = raised.0.clone();

      if let Some(value) = self.select(&value, &arms, frame).transpose() {
        result = value;
      }
    }

    if let Some(finally) = finally
      && self.steps <= Self::LIMIT
    {
      self.body(&finally, frame)?;
    }

    result
  }

  fn unspreadable<T>(value: &Value) -> Result<T> {
    Raised::error(format!(
      "only lists and maps can be spread, found {}",
      value.kind()
    ))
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

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn copying_large_values_is_given_up() {
    let source = "(define foo [0]) (for (_ (range 0 64)) (set! foo [foo foo]))";

    assert!(
      Interpreter::run(&fy_syntax::parse("foo", source).unwrap().data)
        .is_none()
    );
  }

  #[test]
  fn endless_recursion_is_given_up() {
    let module = fy_syntax::parse("foo", "(define (f x) (f x)) (f 0)").unwrap();

    assert!(Interpreter::run(&module.data).is_none());
  }
}
