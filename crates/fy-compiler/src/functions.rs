use super::*;

pub(crate) fn alternative_names(
  items: &[Datum],
  span: Span,
  names: &mut Names,
) -> Result {
  let alternatives = items
    .iter()
    .map(|item| {
      let mut names = Names::new();
      pattern_names(item, &mut names)?;
      names.sort_by(|(a, _), (b, _)| a.cmp(b));
      Ok(names)
    })
    .collect::<Result<Vec<Names>>>()?;

  let Some((first, rest)) = alternatives.split_first() else {
    return Ok(());
  };

  let same = |other: &Names| {
    first
      .iter()
      .map(|(name, _)| name)
      .eq(other.iter().map(|(name, _)| name))
  };

  if !rest.iter().all(same) {
    return Err(CompileError::new(CompileErrorKind::OrNames, span));
  }

  names.extend(first.iter().cloned());

  Ok(())
}

pub fn analyze<E: Environment>(
  module: &Module,
  origin: Origin,
  environment: &mut E,
) -> Analysis<E::Error> {
  let (lambda, mut analysis) =
    Analyzer::new(environment, Namespace::default(), origin, true)
      .analyze(module, &[]);

  if analysis.errors.iter().all(|error| {
    matches!(
      &error.kind,
      CompileErrorKind::Undefined { name, .. } if !is_capitalized(name)
    )
  }) {
    let is_builtin = |name: &str| environment.is_builtin(name);

    let context = LintContext::new(&lambda.body, &analysis.index, &is_builtin);

    analysis.warnings = Linter::run(&context);
  }

  analysis
}

pub(crate) fn claim(
  declared: &mut BTreeSet<Name>,
  name: &Name,
  span: Span,
) -> Result {
  if declared.insert(name.clone()) {
    Ok(())
  } else {
    Err(CompileError::new(
      CompileErrorKind::Duplicate {
        name: name.to_string(),
      },
      span,
    ))
  }
}

pub fn compile<E: Environment>(
  script: &Rc<Script>,
  module: &Module,
  namespace: Namespace,
  locals: &[String],
  environment: &mut E,
) -> Result<Program, Failure<E::Error>> {
  let (
    lambda,
    Analysis {
      defined,
      definitions,
      errors,
      failures,
      namespace,
      ..
    },
  ) = Analyzer::new(environment, namespace, script.origin.clone(), false)
    .analyze(module, locals);

  if let Some((span, failure)) = failures.into_iter().next() {
    return Err(Failure::Import(span, failure));
  }

  if !errors.is_empty() {
    return Err(Failure::Compile(errors));
  }

  Ok(Program {
    defined,
    definitions,
    namespace,
    prototype: Generator::generate(environment, lambda, script),
  })
}

pub(crate) fn distinct_keys(data: &[Datum]) -> Result {
  let mut keys = BTreeSet::new();

  for datum in data {
    if let DatumKind::Pair { key, label, .. } = &datum.kind
      && !keys.insert(key.normalize())
    {
      return Err(CompileError::new(CompileErrorKind::DuplicateKey, *label));
    }
  }

  Ok(())
}

pub fn forms() -> impl Iterator<Item = &'static str> {
  CoreForm::ALL.iter().map(|form| form.name())
}

pub(crate) fn grow<T>(f: impl FnOnce() -> T) -> T {
  const NEEDED: usize = 1 << 19;
  const SIZE: usize = 1 << 22;

  stacker::maybe_grow(NEEDED, SIZE, f)
}

pub fn heights<E: Environment>(
  environment: &E,
  prototype: &Prototype,
) -> Result<BTreeMap<Address, usize>, VerifyError> {
  Verifier::heights(environment, prototype)
}

pub(crate) fn is_capitalized(name: &str) -> bool {
  name.starts_with(|c: char| c.is_ascii_uppercase())
}

pub(crate) fn is_function(target: &Datum) -> bool {
  matches!(
    &target.kind,
    DatumKind::Form(items) if matches!(
      items.first(),
      Some(Datum { kind: DatumKind::Symbol(name), .. })
        if !is_capitalized(&name.text)
    )
  )
}

pub fn lints() -> impl Iterator<Item = &'static str> {
  Linter::LINTS.iter().map(|lint| lint.name())
}

pub(crate) fn pattern_names(datum: &Datum, names: &mut Names) -> Result {
  match &datum.kind {
    DatumKind::Form(items) => {
      let Some((head, items)) = items.split_first() else {
        return Ok(());
      };

      if head.is_keyword("or") {
        alternative_names(items, datum.span, names)
      } else if head.is_keyword("when") {
        items
          .first()
          .map_or(Ok(()), |pattern| pattern_names(pattern, names))
      } else {
        items.iter().try_for_each(|item| pattern_names(item, names))
      }
    }
    DatumKind::List(items) | DatumKind::Map(items) => {
      items.iter().try_for_each(|item| pattern_names(item, names))
    }
    DatumKind::Pair { key, label, value } => match (key, value) {
      (_, Some(value)) => pattern_names(value, names),
      (Key::Symbol(name), None) => {
        names.push((name.clone(), *label));
        Ok(())
      }
      _ => Ok(()),
    },
    DatumKind::Spread(datum) => pattern_names(datum, names),
    DatumKind::Symbol(name) => {
      if name == "else" {
        return Err(CompileError::new(
          CompileErrorKind::Reserved {
            word: name.to_string(),
          },
          datum.span,
        ));
      }

      if name != "_" && !is_capitalized(&name.text) {
        names.push((name.clone(), datum.span));
      }

      Ok(())
    }
    _ => Ok(()),
  }
}

pub(crate) fn target_names(target: &Datum) -> Result<Names> {
  if let DatumKind::Form(items) = &target.kind
    && is_function(target)
  {
    let mut names = Names::new();

    pattern_names(&items[0], &mut names)?;

    if names.is_empty() {
      return Err(CompileError::new(
        CompileErrorKind::Reserved { word: "_".into() },
        items[0].span,
      ));
    }

    return Ok(names);
  }

  if let DatumKind::Symbol(name) = &target.kind
    && is_capitalized(&name.text)
  {
    return Err(CompileError::new(
      CompileErrorKind::Capitalized,
      target.span,
    ));
  }

  let mut names = Names::new();

  pattern_names(target, &mut names)?;

  if matches!(target.kind, DatumKind::Symbol(_)) && names.is_empty() {
    return Err(CompileError::new(
      CompileErrorKind::Reserved { word: "_".into() },
      target.span,
    ));
  }

  Ok(names)
}

pub fn usage(name: &str) -> Option<&'static str> {
  CoreForm::from_name(name).map(CoreForm::usage)
}

#[cfg(test)]
mod tests {
  use {super::*, std::thread};

  #[test]
  fn nesting() {
    #[track_caller]
    fn case(open: &str, close: &str) {
      let source = format!("{}1{}", open.repeat(100), close.repeat(100));

      thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
          let module = fy_syntax::parse("foo", &source).unwrap();

          let script = Rc::new(Script {
            name: "foo".into(),
            origin: Origin::Main,
            text: source.into(),
          });

          compile(
            &script,
            &module,
            Namespace::default(),
            &[],
            &mut TestEnvironment::default(),
          )
          .unwrap();
        })
        .unwrap()
        .join()
        .unwrap();
    }

    case("(let loop (a 1) ", ")");
    case("(match 1 [a] => ", ")");
    case("{a: ", "}");
  }
}
