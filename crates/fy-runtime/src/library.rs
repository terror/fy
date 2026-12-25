use super::*;

pub(crate) struct Library<'a> {
  vm: &'a mut Vm,
}

impl Library<'_> {
  fn collections(&mut self) {
    self.raw_function("contains?", |scope, arguments| {
      let [collection, item] = crate::arguments(arguments)?;

      let (collection, item) = (scope.resolve(collection), scope.resolve(item));

      let vm = &scope.vm;

      let contains = match vm.store.kind(collection) {
        Kind::Map => vm.store.map_get(collection, item)?.is_some(),
        Kind::String => {
          let item = vm
            .store
            .string_value(item)
            .ok_or_else(|| vm.store.kind_error(Kind::String, item))?;

          vm.store.string_value(collection).unwrap().contains(item)
        }
        _ => Store::position(vm.store.items(collection)?, |value| {
          vm.store.equal(value, item)
        })?
        .is_some(),
      };

      scope.value(contains)
    });

    self.raw_function("entries", |scope, arguments| {
      let [map] = crate::arguments(arguments)?;

      let count = scope.vm.store.map_entries(scope.resolve(map))?.len() / 2;

      scope.vm.store.reserve(3 * count * Header::Pair.size())?;

      let entries =
        scope.vm.store.map_entries(scope.resolve(map))?.into_owned();

      let entries = entries
        .chunks(2)
        .map(|entry| scope.vm.store.list(entry))
        .collect::<Vec<Value>>();

      let list = scope.vm.store.list(&entries);

      Ok(scope.push(list))
    });

    self.raw_function("get", |scope, arguments| {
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

      let key = scope.resolve(key);

      let value = scope.vm.store.lookup(scope.resolve(collection), key)?;

      match (value, default) {
        (Some(value), _) => Ok(scope.push(value)),
        (None, Some(default)) => Ok(default),
        (None, None) => Err(
          error::MissingKey {
            key: scope.vm.store.excerpt(key, false),
          }
          .build(),
        ),
      }
    });

    self.raw_function("keys", |scope, arguments| {
      let [map] = crate::arguments(arguments)?;

      scope.column(map, 0)
    });

    self.raw_function("put", |scope, arguments| {
      let [map, key, value] = crate::arguments(arguments)?;

      scope.vm.store.map_kind(scope.resolve(map))?;

      scope.vm.store.reserve(Store::MAP_WORDS)?;

      let map = scope.vm.store.map_put(
        scope.resolve(map),
        scope.resolve(key),
        scope.resolve(value),
      )?;

      Ok(scope.push(map))
    });

    self.raw_function("remove", |scope, arguments| {
      let [map, key] = crate::arguments(arguments)?;

      scope.vm.store.map_kind(scope.resolve(map))?;

      scope.vm.store.reserve(Store::MAP_WORDS)?;

      let map = scope
        .vm
        .store
        .map_remove(scope.resolve(map), scope.resolve(key))?;

      Ok(scope.push(map))
    });

    self.raw_function("reverse", |scope, arguments| {
      let [list] = crate::arguments(arguments)?;

      let count = scope.vm.store.matched_items(scope.resolve(list))?.len();

      scope.vm.store.reserve(count * Header::Pair.size())?;

      let mut items = scope.vm.store.items(scope.resolve(list))?;

      items.reverse();

      let list = scope.vm.store.list(&items);

      Ok(scope.push(list))
    });

    self.raw_function("sort-items", |scope, arguments| {
      let [keys, items] = crate::arguments(arguments)?;

      let count = scope.vm.store.matched_items(scope.resolve(items))?.len();

      scope.vm.store.reserve(count * Header::Pair.size())?;

      let entries = scope
        .vm
        .store
        .items(scope.resolve(keys))?
        .into_iter()
        .zip(scope.vm.store.items(scope.resolve(items))?)
        .collect::<Vec<(Value, Value)>>();

      let items = scope
        .vm
        .store
        .sort(entries)?
        .into_iter()
        .map(|(_, item)| item)
        .collect::<Vec<Value>>();

      let list = scope.vm.store.list(&items);

      Ok(scope.push(list))
    });

    self.raw_function("values", |scope, arguments| {
      let [map] = crate::arguments(arguments)?;

      scope.column(map, 1)
    });
  }

  fn function<Signature>(
    &mut self,
    name: &str,
    function: impl Function<Signature>,
  ) {
    self.raw_function(name, move |scope, arguments| {
      function.call(scope, arguments)
    });
  }

  fn integral(value: f64) -> Result<Number> {
    Number::truncate(value)
      .map(Number::Integer)
      .context(error::Overflow)
  }

  pub(crate) fn load(vm: &mut Vm) {
    let mut library = Library { vm };

    library.collections();
    library.numbers();
    library.strings();

    library.raw_function("error", |scope, arguments| {
      ensure! {
        !arguments.is_empty(),
        error::ArgumentsMinimum { actual: 0usize, expected: 1usize },
      }

      Err(
        error::Host {
          message: scope.join(arguments, " ")?,
        }
        .build(),
      )
    });

    library.raw_function("print", |scope, arguments| {
      let text = scope.join(arguments, " ")?;

      writeln!(scope.vm.output, "{text}").context(error::Output)?;

      scope.value(())
    });

    library.raw_function("raise", |scope, arguments| {
      let [value] = crate::arguments(arguments)?;

      let value = scope.resolve(value);

      Err(scope.vm.store.raised(value))
    });

    library.raw_function("read-line", |scope, arguments| {
      let [] = crate::arguments(arguments)?;

      match scope.vm.read_line()? {
        None => scope.value(()),
        Some(line) => scope.value(line),
      }
    });

    for intrinsic in Intrinsic::ALL
      .iter()
      .copied()
      .filter(|intrinsic| !matches!(intrinsic, Intrinsic::Get | Intrinsic::Nil))
    {
      library.raw_function(intrinsic.name(), move |scope, arguments| {
        ensure! {
          arguments.len() == intrinsic.arity(),
          error::Arguments {
            actual: arguments.len(),
            expected: intrinsic.arity(),
          },
        }

        scope.vm.store.reserve(Header::Pair.size())?;

        let mut values =
          arguments.iter().map(|argument| scope.resolve(*argument));

        let left = values.next().unwrap();

        let right = values.next().unwrap_or(Value::NIL);

        let value = scope.vm.store.intrinsic(intrinsic, left, right)?;

        Ok(scope.push(value))
      });
    }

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
      library.raw_function(name, move |scope, arguments| {
        let [value] = crate::arguments(arguments)?;

        let matches = kinds.contains(&scope.kind(value));

        scope.value(matches)
      });
    }
  }

  fn numbers(&mut self) {
    for operator in [
      Operator::Equal,
      Operator::Greater,
      Operator::GreaterOrEqual,
      Operator::Less,
      Operator::LessOrEqual,
    ] {
      self.raw_function(operator.name(), move |scope, arguments| {
        for pair in arguments.windows(2) {
          let (left, right) = (scope.resolve(pair[0]), scope.resolve(pair[1]));

          if scope.vm.store.binary(operator, left, right)? == Value::FALSE {
            return scope.value(false);
          }
        }

        scope.value(true)
      });
    }

    for (operator, identity) in [(Operator::Add, 0), (Operator::Multiply, 1)] {
      self.raw_function(operator.name(), move |scope, arguments| {
        let (total, arguments) = match arguments {
          [] | [_] => (scope.value(identity)?, arguments),
          [first, arguments @ ..] => {
            let first = scope.resolve(*first);

            (scope.push(first), arguments)
          }
        };

        for argument in arguments {
          let (left, right) = (scope.resolve(total), scope.resolve(*argument));

          let value = scope.vm.store.binary(operator, left, right)?;

          scope.replace(total, value);
        }

        Ok(total)
      });
    }

    for (operator, identity) in [(Operator::Divide, 1), (Operator::Subtract, 0)]
    {
      self.raw_function(operator.name(), move |scope, arguments| {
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

          let value = scope.vm.store.binary(operator, left, right)?;

          scope.replace(total, value);
        }

        Ok(total)
      });
    }

    self.function("abs", |value: Number| match value {
      Number::Float(value) => Ok(Number::Float(value.abs())),
      Number::Integer(value) => value
        .checked_abs()
        .map(Number::Integer)
        .context(error::Overflow),
    });

    self.function("ceiling", |value: Number| match value {
      Number::Float(value) => Self::integral(value.ceil()),
      Number::Integer(_) => Ok(value),
    });

    self.function("floor", |value: Number| match value {
      Number::Float(value) => Self::integral(value.floor()),
      Number::Integer(_) => Ok(value),
    });

    for operator in [Operator::Quotient, Operator::Remainder] {
      self.raw_function(operator.name(), move |scope, arguments| {
        let [left, right] = crate::arguments(arguments)?;

        let (left, right) = (scope.resolve(left), scope.resolve(right));

        let value = scope.vm.store.binary(operator, left, right)?;

        Ok(scope.push(value))
      });
    }

    self.function("parse-number", |text: String| text.parse::<Number>());

    self.function("round", |value: Number| match value {
      Number::Float(value) => Self::integral(value.round()),
      Number::Integer(_) => Ok(value),
    });

    self.function("sqrt", |value: Number| value.to_float().sqrt());
  }

  fn raw_function(
    &mut self,
    name: &str,
    function: impl for<'scope, 'env> Fn(
      &mut Scope<'scope, 'env>,
      &[Handle<'scope>],
    ) -> Result<Handle<'scope>>
    + 'static,
  ) {
    let index = self.vm.global(name);

    self.vm.store.globals[index] = Value::function(
      self
        .vm
        .store
        .functions
        .push((name.into(), Native::new(function))),
    );

    self.vm.builtins.insert(
      name.into(),
      Binding::Global {
        assignable: false,
        index,
      },
    );
  }

  fn strings(&mut self) {
    self.raw_function("characters", |scope, arguments| {
      let [text] = crate::arguments(arguments)?;

      let text = scope.extract::<String>(text)?;

      scope.strings(
        text
          .char_indices()
          .map(|(start, c)| &text[start..start + c.len_utf8()]),
      )
    });

    self.function("ends-with?", |text: String, suffix: String| {
      text.ends_with(&suffix)
    });

    self.raw_function("join", |scope, arguments| {
      let [list, separator] = crate::arguments(arguments)?;

      let separator = scope.extract::<String>(separator)?;

      let items = scope.vm.store.items(scope.resolve(list))?;

      let text = scope.vm.store.join(&items, &separator)?;

      scope.value(text)
    });

    self.function("lowercase", |text: String| text.to_lowercase());

    self.raw_function("replace", |scope, arguments| {
      let [text, from, to] = crate::arguments(arguments)?;

      let text = scope.extract::<String>(text)?;
      let from = scope.extract::<String>(from)?;
      let to = scope.extract::<String>(to)?;

      let length = text.matches(&from).count().saturating_mul(to.len());

      scope.vm.store.reserve(length / size_of::<u64>())?;

      scope.value(text.replace(&from, &to))
    });

    self.function("slice", |text: String, start: i64, end: i64| {
      let length = text.chars().count();

      let range = usize::try_from(start).ok().zip(usize::try_from(end).ok());

      let (skip, take) = range
        .filter(|(start, end)| start <= end && *end <= length)
        .map(|(start, end)| (start, end - start))
        .context(error::SliceRange { end, length, start })?;

      Ok::<String, Error>(text.chars().skip(skip).take(take).collect())
    });

    self.raw_function("split", |scope, arguments| {
      let [text, separator] = crate::arguments(arguments)?;

      let text = scope.extract::<String>(text)?;
      let separator = scope.extract::<String>(separator)?;

      scope.strings(text.split(&separator))
    });

    self.function("starts-with?", |text: String, prefix: String| {
      text.starts_with(&prefix)
    });

    self.raw_function("string", |scope, arguments| {
      let text = scope.join(arguments, "")?;

      scope.value(text)
    });

    self.raw_function("symbol", |scope, arguments| {
      let [name] = crate::arguments(arguments)?;

      let name = scope.extract::<String>(name)?;

      let name = scope.vm.store.intern(&name);

      Ok(scope.push(Value::symbol(name)))
    });

    self.function("trim", |text: String| text.trim().to_string());

    self.function("uppercase", |text: String| text.to_uppercase());

    self.raw_function("words", |scope, arguments| {
      let [text] = crate::arguments(arguments)?;

      let text = scope.extract::<String>(text)?;

      scope.strings(text.split_whitespace())
    });
  }
}
