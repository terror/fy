use super::*;

mod builtins;
mod patterns;

pub(crate) struct Interpreter {
  depth: usize,
  frames: Vec<Weak<Frame>>,
  output: String,
  steps: usize,
}

impl Interpreter {
  const BUILTINS: [&'static str; 70] = [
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
    self.charge(1)?;

    match function {
      Value::Builtin(name) => self.builtin(name, &arguments),
      Value::Function(closure) => {
        let frame = self.enter(closure, arguments)?;

        self.body(&closure.body, &frame)
      }
      Value::Predicate(structure) => Ok(Value::Boolean(matches!(
        &arguments[0],
        Value::Instance(other, _) if Rc::ptr_eq(structure, other)
      ))),
      value => Raised::kind("function", value),
    }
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
        labels.insert(name.text.clone(), self.evaluate(value, frame)?);
      } else {
        positional.push(self.evaluate(argument, frame)?);
      }
    }

    if let Value::Constructor(structure) = &function {
      return self.construct(structure, positional, labels);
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

      let frame = self.enter(closure, positional)?;

      let value = match labels.remove(&name.text) {
        Some(value) => value,
        None => self.evaluate(default, &frame)?,
      };

      frame.define(&name.text, value);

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

  fn construct(
    &mut self,
    structure: &Rc<Structure>,
    mut fields: Vec<Value>,
    mut labels: BTreeMap<String, Value>,
  ) -> Result<Value> {
    self.charge(1)?;

    for datum in &structure.labels {
      let DatumKind::Pair {
        key: Key::Symbol(name),
        value: Some(default),
        ..
      } = &datum.kind
      else {
        unreachable!("{datum} is never generated");
      };

      fields.push(match labels.remove(&name.text) {
        Some(value) => value,
        None => self.evaluate(default, &structure.frame)?,
      });
    }

    Ok(Value::Instance(structure.clone(), fields))
  }

  fn enter(
    &mut self,
    closure: &Closure,
    arguments: Vec<Value>,
  ) -> Result<Rc<Frame>> {
    let frame = Frame::child(&closure.frame);

    for (parameter, value) in closure.parameters.iter().zip(arguments) {
      if !self.pattern(parameter, &value, &frame)? {
        return Raised::mismatch(&value);
      }
    }

    Ok(frame)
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
      DatumKind::Path { fields, object } => {
        let mut value = self.evaluate(object, frame)?;

        for field in fields {
          value = Self::member(&value, field)?;
        }

        value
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
            DatumKind::Form(items) if matches!(&items[0].kind, DatumKind::Symbol(name) if name.text == "fn") => {
              self.lambda(Self::symbol(target), &items[1], &items[2..], frame)
            }
            _ => self.evaluate(&body[0], frame)?,
          };

          frame.define(Self::symbol(target), value);
        }

        Value::Nil
      }
      ("fn", [parameters, body @ ..]) => {
        self.lambda("", parameters, body, frame)
      }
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

        frame.define(Self::symbol(name), Value::Constructor(structure));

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

  fn items(datum: &Datum) -> &[Datum] {
    match &datum.kind {
      DatumKind::Form(items) => items,
      kind => unreachable!("{kind:?} is not a form"),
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
          Some(Value::String(name.text.clone())),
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
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn endless_recursion_is_given_up() {
    let module = fy_syntax::parse("foo", "(define (f x) (f x)) (f 0)").unwrap();

    assert!(Interpreter::run(&module.data).is_none());
  }
}
