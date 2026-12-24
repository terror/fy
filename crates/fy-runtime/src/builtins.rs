use super::*;

impl Vm {
  fn builtin(
    &mut self,
    name: &str,
    function: impl for<'scope, 'env> Fn(
      &mut Scope<'scope, 'env>,
      &[Handle<'scope>],
    ) -> Result<Handle<'scope>>
    + 'static,
  ) {
    let index = self.global(name);

    self.globals[index] = Value::function(self.functions.len());

    self.functions.push((name.into(), Native::new(function)));

    self.builtins.insert(
      name.into(),
      Binding::Global {
        assignable: false,
        index,
      },
    );
  }

  fn builtin_function<Signature>(
    &mut self,
    name: &str,
    function: impl Function<Signature>,
  ) {
    self.builtin(name, move |scope, arguments| {
      function.call(scope, arguments)
    });
  }

  fn integral(value: f64) -> Result<Number> {
    Number::truncate(value)
      .map(Number::Integer)
      .context(error::Overflow)
  }

  pub(crate) fn load_builtins(&mut self) {
    self.load_collections();
    self.load_numbers();
    self.load_strings();

    self.builtin("error", |scope, arguments| {
      Err(
        error::Host {
          message: scope.join(arguments, " "),
        }
        .build(),
      )
    });

    self.builtin("not", |scope, arguments| {
      let [value] = crate::arguments(arguments)?;

      let truthy = scope.resolve(value).is_truthy();

      scope.value(!truthy)
    });

    self.builtin("print", |scope, arguments| {
      let text = scope.join(arguments, " ");

      writeln!(scope.vm.output, "{text}").context(error::Output)?;

      scope.value(())
    });

    self.builtin("raise", |scope, arguments| {
      let [value] = crate::arguments(arguments)?;

      let value = scope.resolve(value);

      Err(scope.vm.raised(value))
    });

    self.builtin("read-line", |scope, arguments| {
      let [] = crate::arguments(arguments)?;

      let mut line = String::new();

      let count = scope.vm.input.read_line(&mut line).context(error::Input)?;

      if count == 0 {
        return scope.value(());
      }

      let line = line.strip_suffix('\n').unwrap_or(&line);

      scope.value(line.strip_suffix('\r').unwrap_or(line))
    });

    let kinds: [(&str, &'static [Kind]); 10] = [
      ("boolean?", &[Kind::Boolean]),
      ("float?", &[Kind::Float]),
      ("function?", &[Kind::Function]),
      ("integer?", &[Kind::Integer]),
      ("list?", &[Kind::List]),
      ("map?", &[Kind::Map]),
      ("nil?", &[Kind::Nil]),
      ("number?", &[Kind::Float, Kind::Integer]),
      ("string?", &[Kind::String]),
      ("symbol?", &[Kind::Symbol]),
    ];

    for (name, kinds) in kinds {
      self.builtin(name, move |scope, arguments| {
        let [value] = crate::arguments(arguments)?;

        let matches = kinds.contains(&scope.kind(value));

        scope.value(matches)
      });
    }
  }

  fn load_collections(&mut self) {
    self.builtin("cons", |scope, arguments| {
      let [first, rest] = crate::arguments(arguments)?;

      scope.cons(first, rest)
    });

    self.builtin("contains?", |scope, arguments| {
      let [collection, item] = crate::arguments(arguments)?;

      let (collection, item) = (scope.resolve(collection), scope.resolve(item));

      let vm = &scope.vm;

      let contains = match vm.kind(collection) {
        Kind::Map => vm.find(vm.map_entries(collection)?, item).is_some(),
        Kind::String => {
          let item = vm
            .string_value(item)
            .ok_or_else(|| vm.kind_error(Kind::String, item))?;

          vm.string_value(collection).unwrap().contains(item)
        }
        _ => vm
          .items(collection)?
          .into_iter()
          .any(|value| vm.equal(value, item)),
      };

      scope.value(contains)
    });

    self.builtin("empty?", |scope, arguments| {
      let [value] = crate::arguments(arguments)?;

      let value = scope.resolve(value);

      let empty = match scope.vm.string_value(value) {
        Some(text) => text.is_empty(),
        None if scope.vm.split(value).is_some() => false,
        None => scope.vm.length(value)? == 0,
      };

      scope.value(empty)
    });

    self.builtin("entries", |scope, arguments| {
      let [map] = crate::arguments(arguments)?;

      let count = scope.vm.map_entries(scope.resolve(map))?.len() / 2;

      scope.vm.reserve(3 * count * Header::Pair.size());

      let entries = scope.vm.map_entries(scope.resolve(map))?.to_vec();

      let entries = entries
        .chunks(2)
        .map(|entry| scope.vm.list(entry))
        .collect::<Vec<Value>>();

      let list = scope.vm.list(&entries);

      Ok(scope.push(list))
    });

    self.builtin("first", |scope, arguments| {
      let [list] = crate::arguments(arguments)?;

      scope.first(list)
    });

    self.builtin("get", |scope, arguments| {
      let (collection, key, default) = match arguments {
        [collection, key] => (*collection, *key, None),
        [collection, key, default] => (*collection, *key, Some(*default)),
        _ => {
          return Err(
            error::Arguments {
              actual: arguments.len(),
              expected: 2usize,
            }
            .build(),
          );
        }
      };

      let (collection, key) = (scope.resolve(collection), scope.resolve(key));

      let vm = &scope.vm;

      let value = if vm.kind(collection) == Kind::List {
        let Some(Number::Integer(index)) = vm.number(key) else {
          return Err(vm.kind_error(Kind::Integer, key));
        };

        usize::try_from(index)
          .ok()
          .and_then(|index| vm.items(collection).ok()?.get(index).copied())
      } else {
        vm.find(vm.map_entries(collection)?, key)
      };

      match (value, default) {
        (Some(value), _) => Ok(scope.push(value)),
        (None, Some(default)) => Ok(default),
        (None, None) => Err(
          error::MissingKey {
            key: scope.vm.display(key, false),
          }
          .build(),
        ),
      }
    });

    self.builtin("keys", |scope, arguments| {
      let [map] = crate::arguments(arguments)?;

      scope.column(map, 0)
    });

    self.builtin("length", |scope, arguments| {
      let [value] = crate::arguments(arguments)?;

      let length = scope.vm.length(scope.resolve(value))?;

      scope.value(length)
    });

    self.builtin("put", |scope, arguments| {
      let [map, key, value] = crate::arguments(arguments)?;

      let count = scope.vm.map_entries(scope.resolve(map))?.len();

      scope.vm.reserve(3 + count);

      let mut entries = scope.vm.map_entries(scope.resolve(map))?.to_vec();

      scope
        .vm
        .insert(&mut entries, scope.resolve(key), scope.resolve(value));

      let map = scope.vm.heap.allocate(Object::Map(&entries));

      Ok(scope.push(map))
    });

    self.builtin("remove", |scope, arguments| {
      let [map, key] = crate::arguments(arguments)?;

      let count = scope.vm.map_entries(scope.resolve(map))?.len();

      scope.vm.reserve(1 + count);

      let key = scope.resolve(key);

      let entries = scope
        .vm
        .map_entries(scope.resolve(map))?
        .chunks(2)
        .filter(|entry| !scope.vm.equal(entry[0], key))
        .flatten()
        .copied()
        .collect::<Vec<Value>>();

      let map = scope.vm.heap.allocate(Object::Map(&entries));

      Ok(scope.push(map))
    });

    self.builtin("rest", |scope, arguments| {
      let [list] = crate::arguments(arguments)?;

      scope.rest(list)
    });

    self.builtin("values", |scope, arguments| {
      let [map] = crate::arguments(arguments)?;

      scope.column(map, 1)
    });
  }

  fn load_numbers(&mut self) {
    for operator in [
      Operator::Equal,
      Operator::Greater,
      Operator::GreaterOrEqual,
      Operator::Less,
      Operator::LessOrEqual,
    ] {
      self.builtin(operator.name(), move |scope, arguments| {
        for pair in arguments.windows(2) {
          let (left, right) = (scope.resolve(pair[0]), scope.resolve(pair[1]));

          if scope.vm.binary(operator, left, right)? == Value::FALSE {
            return scope.value(false);
          }
        }

        scope.value(true)
      });
    }

    for (operator, identity) in [(Operator::Add, 0), (Operator::Multiply, 1)] {
      self.builtin(operator.name(), move |scope, arguments| {
        let total = scope.value(identity)?;

        for argument in arguments {
          let (left, right) = (scope.resolve(total), scope.resolve(*argument));

          let value = scope.vm.binary(operator, left, right)?;

          scope.replace(total, value);
        }

        Ok(total)
      });
    }

    for (operator, identity) in [(Operator::Divide, 1), (Operator::Subtract, 0)]
    {
      self.builtin(operator.name(), move |scope, arguments| {
        let (total, arguments) = match arguments {
          [] => {
            return Err(
              error::ArgumentsMinimum {
                actual: 0usize,
                expected: 1usize,
              }
              .build(),
            );
          }
          [_] => (scope.value(identity)?, arguments),
          [first, arguments @ ..] => {
            let first = scope.resolve(*first);

            (scope.push(first), arguments)
          }
        };

        for argument in arguments {
          let (left, right) = (scope.resolve(total), scope.resolve(*argument));

          let value = scope.vm.binary(operator, left, right)?;

          scope.replace(total, value);
        }

        Ok(total)
      });
    }

    self.builtin_function("abs", |value: Number| match value {
      Number::Float(value) => Ok(Number::Float(value.abs())),
      Number::Integer(value) => value
        .checked_abs()
        .map(Number::Integer)
        .context(error::Overflow),
    });

    self.builtin_function("ceiling", |value: Number| match value {
      Number::Float(value) => Self::integral(value.ceil()),
      Number::Integer(_) => Ok(value),
    });

    self.builtin_function("div", |a: i64, b: i64| {
      ensure!(b != 0, error::DivisionByZero);

      a.checked_div_euclid(b).context(error::Overflow)
    });

    self.builtin_function("floor", |value: Number| match value {
      Number::Float(value) => Self::integral(value.floor()),
      Number::Integer(_) => Ok(value),
    });

    self.builtin_function("mod", |a: i64, b: i64| {
      ensure!(b != 0, error::DivisionByZero);

      Ok::<i64, Error>(a.checked_rem_euclid(b).unwrap_or_default())
    });

    self
      .builtin_function("parse-number", |text: String| text.parse::<Number>());

    self.builtin_function("round", |value: Number| match value {
      Number::Float(value) => Self::integral(value.round()),
      Number::Integer(_) => Ok(value),
    });

    self.builtin_function("sqrt", |value: Number| value.to_float().sqrt());
  }

  fn load_strings(&mut self) {
    self.builtin_function("characters", |text: String| {
      text.chars().map(String::from).collect::<Vec<String>>()
    });

    self.builtin_function("ends-with?", |text: String, suffix: String| {
      text.ends_with(&suffix)
    });

    self.builtin("join", |scope, arguments| {
      let [list, separator] = crate::arguments(arguments)?;

      let separator = scope.extract::<String>(separator)?;

      let text = scope
        .vm
        .items(scope.resolve(list))?
        .into_iter()
        .map(|value| scope.vm.display(value, false))
        .collect::<Vec<String>>()
        .join(&separator);

      scope.value(text)
    });

    self.builtin_function("lowercase", |text: String| text.to_lowercase());

    self
      .builtin_function("replace", |text: String, from: String, to: String| {
        text.replace(&from, &to)
      });

    self.builtin_function("slice", |text: String, start: usize, end: usize| {
      let length = text.chars().count();

      ensure! {
        start <= end && end <= length,
        error::SliceRange { end, length, start },
      }

      Ok::<String, Error>(text.chars().skip(start).take(end - start).collect())
    });

    self.builtin_function("split", |text: String, separator: String| {
      text
        .split(&separator)
        .map(String::from)
        .collect::<Vec<String>>()
    });

    self.builtin_function("starts-with?", |text: String, prefix: String| {
      text.starts_with(&prefix)
    });

    self.builtin("string", |scope, arguments| {
      let text = scope.join(arguments, "");

      scope.value(text)
    });

    self.builtin("symbol", |scope, arguments| {
      let [name] = crate::arguments(arguments)?;

      let name = scope.extract::<String>(name)?;

      let name = scope.vm.intern(&name);

      Ok(scope.push(Value::symbol(name)))
    });

    self.builtin_function("trim", |text: String| text.trim().to_string());

    self.builtin_function("uppercase", |text: String| text.to_uppercase());

    self.builtin_function("words", |text: String| {
      text
        .split_whitespace()
        .map(String::from)
        .collect::<Vec<String>>()
    });
  }
}
