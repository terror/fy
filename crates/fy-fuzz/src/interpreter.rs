use super::*;

pub(crate) struct Interpreter {
  frames: Vec<Weak<Frame>>,
  output: String,
  steps: usize,
}

impl Interpreter {
  const BUILTINS: [&'static str; 35] = [
    "*",
    "+",
    "-",
    "/",
    "<",
    "<=",
    "=",
    ">",
    ">=",
    "append",
    "cons",
    "contains?",
    "div",
    "drop",
    "empty?",
    "filter",
    "first",
    "fold",
    "get",
    "join",
    "length",
    "map",
    "mod",
    "not",
    "print",
    "put",
    "range",
    "remove",
    "rest",
    "reverse",
    "sort",
    "string",
    "take",
    "values",
    "error",
  ];
  const LIMIT: usize = 100_000;

  fn apply(
    &mut self,
    function: &Value,
    arguments: Vec<Value>,
  ) -> Result<Value> {
    self.charge(1)?;

    match function {
      Value::Builtin(name) => self.builtin(name, &arguments),
      Value::Function(closure) => {
        let frame = Frame::child(&closure.frame);

        for (parameter, value) in closure.parameters.iter().zip(arguments) {
          frame.define(Self::symbol(parameter), value);
        }

        self.body(&closure.body, &frame)
      }
      value => Raised::kind("function", value),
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

  fn body(&mut self, data: &[Datum], frame: &Rc<Frame>) -> Result<Value> {
    let frame = Frame::child(frame);

    self.sequence(data, &frame)
  }

  fn builtin(&mut self, name: &str, arguments: &[Value]) -> Result<Value> {
    Ok(match (name, arguments) {
      ("*" | "+" | "-", [first, second, rest @ ..]) => iter::once(second)
        .chain(rest)
        .try_fold(first.clone(), |total, value| {
          Self::arithmetic(name, &total, value)
        })?,
      ("<" | "<=" | ">" | ">=", [left, right]) => {
        Value::Boolean(Self::ordered(name, left, right)?)
      }
      ("=", [left, right]) => Value::Boolean(left.equal(right)),
      ("append", [left, right]) => {
        let left = Self::spread(left)?;
        let right = Self::spread(right)?;
        self.charge(left.len() + right.len())?;
        Value::List([left, right].concat())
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
            return Raised::error(format!("missing key `{}`", key.text()));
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
      ("not", [value]) => Value::Boolean(!value.is_truthy()),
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
      ("rest", [list]) => match Self::list(list)?.split_first() {
        Some((_, rest)) => Value::List(rest.to_vec()),
        None => return Raised::error("list is empty"),
      },
      ("reverse", [list]) => {
        Value::List(Self::matched(list)?.iter().rev().cloned().collect())
      }
      ("sort", [list]) => Value::List(Self::sort(Self::matched(list)?)?),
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

    let mut labels = BTreeMap::new();

    let mut positional = Vec::new();

    for argument in arguments {
      if let DatumKind::Pair {
        key: Key::Symbol(name),
        value: Some(value),
        ..
      } = &argument.kind
      {
        labels.insert(name.clone(), self.evaluate(value, frame)?);
      } else {
        positional.push(self.evaluate(argument, frame)?);
      }
    }

    if let Value::Function(closure) = &function
      && let Some(Datum {
        kind:
          DatumKind::Pair {
            key: Key::Symbol(name),
            value: Some(default),
            ..
          },
        ..
      }) = closure.parameters.last()
    {
      self.charge(1)?;

      let frame = Frame::child(&closure.frame);

      for (parameter, value) in closure.parameters.iter().zip(positional) {
        frame.define(Self::symbol(parameter), value);
      }

      let value = match labels.remove(name) {
        Some(value) => value,
        None => self.evaluate(default, &frame)?,
      };

      frame.define(name, value);

      return self.body(&closure.body, &frame);
    }

    self.apply(&function, positional)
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

  fn evaluate(&mut self, datum: &Datum, frame: &Rc<Frame>) -> Result<Value> {
    self.charge(1)?;

    Ok(match &datum.kind {
      DatumKind::Boolean(value) => Value::Boolean(*value),
      DatumKind::Float(value) => Value::Float(*value),
      DatumKind::Form(items) => self.form(items, frame)?,
      DatumKind::Integer(value) => Value::Integer(*value),
      DatumKind::List(items) => {
        let mut list = Vec::new();

        for item in items {
          if let DatumKind::Spread(datum) = &item.kind {
            let value = self.evaluate(datum, frame)?;

            list.push(Err(value));
          } else {
            list.push(Ok(self.evaluate(item, frame)?));
          }
        }

        let mut values = Vec::new();

        for item in list {
          match item {
            Err(value) => values.extend_from_slice(Self::spread(&value)?),
            Ok(value) => values.push(value),
          }
        }

        self.charge(values.len())?;

        Value::List(values)
      }
      DatumKind::Map(items) => self.map_literal(Vec::new(), items, frame)?,
      DatumKind::Nil => Value::Nil,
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
        Some(value) => value,
        None if Self::BUILTINS.contains(&name.text.as_str()) => {
          Value::Builtin(name.to_string())
        }
        None => unreachable!("`{name}` is always defined"),
      },
      kind => unreachable!("{kind:?} is never generated"),
    })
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
      ("define", [target, body @ ..]) => {
        if let DatumKind::Form(items) = &target.kind {
          frame.define(
            Self::symbol(&items[0]),
            self.closure(Closure {
              body: body.to_vec(),
              frame: frame.clone(),
              parameters: items[1..].to_vec(),
            }),
          );
        } else {
          let value = self.evaluate(&body[0], frame)?;
          frame.define(Self::symbol(target), value);
        }

        Value::Nil
      }
      ("fn", [parameters, body @ ..]) => self.closure(Closure {
        body: body.to_vec(),
        frame: frame.clone(),
        parameters: Self::items(parameters).to_vec(),
      }),
      ("for", [binding, body @ ..]) => {
        let [name, list] = Self::items(binding) else {
          unreachable!("loops have one binding");
        };

        let list = self.evaluate(list, frame)?;

        for item in Self::list(&list)? {
          let frame = Frame::child(frame);
          frame.define(Self::symbol(name), item.clone());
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
        self.select(&value, arms, frame)?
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
      ("try", clauses) => self.try_form(clauses, frame)?,
      ("unless" | "when", [test, body @ ..]) => {
        if self.evaluate(test, frame)?.is_truthy() == (name == "when") {
          self.body(body, frame)?
        } else {
          Value::Nil
        }
      }
      ("with", [object, entries @ ..]) => {
        match self.evaluate(object, frame)? {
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
          key: Key::Symbol(name),
          value: Some(value),
          ..
        } => entries.push((
          Some(Value::String(name.clone())),
          self.evaluate(value, frame)?,
        )),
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
      value => Raised::error(format!("no pattern matches {value}")),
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
        "Error" => match value {
          Value::Error(message) => {
            self.pattern(&items[1], &Value::String(message.clone()), frame)?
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
      (DatumKind::Integer(expected), value) => {
        Value::Integer(*expected).equal(value)
      }
      (DatumKind::List(patterns), Value::List(items)) => match &patterns[..] {
        [] => items.is_empty(),
        [first, rest] if let DatumKind::Spread(rest) = &rest.kind => {
          if let Some((head, tail)) = items.split_first() {
            self.pattern(first, head, frame)?
              && self.pattern(rest, &Value::List(tail.to_vec()), frame)?
          } else {
            false
          }
        }
        patterns => unreachable!("{patterns:?} is never generated"),
      },
      (DatumKind::Symbol(name), value) => {
        if *name != *"_" {
          frame.define(&name.text, value.clone());
        }

        true
      }
      _ => false,
    })
  }

  pub(crate) fn run(data: &[Datum]) -> Option<(Result<Value, String>, String)> {
    let mut interpreter = Self {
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
  ) -> Result<Value> {
    for arm in arms {
      let DatumKind::Arm { pattern, result } = &arm.kind else {
        unreachable!("matches only contain arms");
      };

      let frame = Frame::child(frame);

      if self.pattern(pattern, value, &frame)? {
        return self.evaluate(result, &frame);
      }
    }

    Raised::error(format!("no pattern matches {value}"))
  }

  fn sequence(&mut self, data: &[Datum], frame: &Rc<Frame>) -> Result<Value> {
    let mut value = Value::Nil;

    for datum in data {
      value = self.evaluate(datum, frame)?;
    }

    Ok(value)
  }

  fn sort(list: &[Value]) -> Result<Vec<Value>> {
    if list.len() < 2 {
      return Ok(list.to_vec());
    }

    let (left, right) = list.split_at(list.len() / 2);

    let (left, right) = (Self::sort(left)?, Self::sort(right)?);

    let (mut left, mut right) = (left.as_slice(), right.as_slice());

    let mut merged = Vec::new();

    while let ([a, left_rest @ ..], [b, right_rest @ ..]) = (left, right) {
      if Self::ordered("<", b, a)? {
        merged.push(b.clone());
        right = right_rest;
      } else {
        merged.push(a.clone());
        left = left_rest;
      }
    }

    Ok([&merged, left, right].concat())
  }

  fn spread(value: &Value) -> Result<&[Value]> {
    match value {
      Value::List(items) => Ok(items),
      Value::Map(_) => Raised::error("maps can't be spread into lists"),
      value => Raised::error(format!(
        "only lists and maps can be spread, found {}",
        value.kind()
      )),
    }
  }

  fn symbol(datum: &Datum) -> &str {
    match &datum.kind {
      DatumKind::Symbol(name) => &name.text,
      kind => unreachable!("{kind:?} is not a symbol"),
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

      if matches!(value, Value::Error(_)) {
        result = self.select(&value, &arms, frame);
      }
    }

    if let Some(finally) = finally
      && self.steps <= Self::LIMIT
    {
      self.body(&finally, frame)?;
    }

    result
  }
}
