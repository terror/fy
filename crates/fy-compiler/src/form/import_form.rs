use super::*;

type Import = ((Name, Span), Binding, SymbolKind);

pub(crate) struct ImportForm;

impl ImportForm {
  fn import<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    span: Span,
  ) -> Result<Vec<Import>> {
    let Some((
      Datum {
        kind: DatumKind::Symbol(path),
        span: path_span,
      },
      options,
    )) = items.split_first()
    else {
      return Self::malformed(span);
    };

    let mut name = Name {
      marks: path.marks.clone(),
      text: path.text.rsplit('/').next().unwrap().into(),
    };

    let path = &path.text;

    let mut only = None;

    for option in options {
      match &option.kind {
        DatumKind::Pair {
          key: Key::Symbol(key),
          value: Some(value),
          ..
        } => match (key.text.as_str(), &value.kind) {
          ("as", DatumKind::Symbol(alias)) => name.clone_from(alias),
          ("only", DatumKind::List(names)) => only = Some(names),
          _ => return Self::malformed(option.span),
        },
        _ => return Self::malformed(option.span),
      }
    }

    if let Some(host) = path.strip_prefix("host/") {
      if only.is_some() {
        return Self::malformed(span);
      }

      let binding = Binding::Global {
        assignable: false,
        index: lowerer.resolver.environment.host(host),
      };

      return Ok(vec![((name, *path_span), binding, SymbolKind::Variable)]);
    }

    let namespace = match lowerer.resolver.environment.import(path) {
      Ok(namespace) => Some(namespace),
      Err(failure) => {
        lowerer.failures.push((*path_span, failure));
        None
      }
    };

    let Some(only) = only else {
      return Ok(vec![(
        (name, *path_span),
        Binding::Module(path.clone()),
        SymbolKind::Module { path: path.clone() },
      )]);
    };

    Self::names(lowerer, path, only, namespace.as_ref())
  }

  fn names<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    path: &str,
    names: &[Datum],
    namespace: Option<&Namespace>,
  ) -> Result<Vec<Import>> {
    names
      .iter()
      .map(|datum| {
        let DatumKind::Symbol(name) = &datum.kind else {
          return Self::malformed(datum.span);
        };

        let binding = match namespace {
          Some(namespace)
            if namespace.exports.contains(&name.text.as_str().into()) =>
          {
            namespace.bindings[&name.text.as_str().into()].imported()
          }
          Some(namespace) => {
            return Err(CompileError::new(
              Resolver::<'_, E>::not_exported(path, &name.text, namespace),
              datum.span,
            ));
          }
          None => Binding::Global {
            assignable: false,
            index: lowerer.resolver.environment.global(&name.text),
          },
        };

        Ok((
          (name.clone(), datum.span),
          binding,
          SymbolKind::Imported {
            module: path.into(),
          },
        ))
      })
      .collect()
  }
}

impl Form for ImportForm {
  const NAME: &'static str = "import";
  const PLACEMENT: Placement = Placement::Top;
  const USAGE: &'static str = "(import path/name as: name only: [name ...])";

  fn lower<E: Environment>(
    _lowerer: &mut Lowerer<'_, E>,
    _items: &[Datum],
    _span: Span,
  ) -> Result<ExpressionKind> {
    Ok(ExpressionKind::Constant(Literal::Nil))
  }

  fn prepare<E: Environment>(
    lowerer: &mut Lowerer<'_, E>,
    items: &[Datum],
    span: Span,
    declared: &mut BTreeSet<Name>,
  ) -> Result {
    for ((name, span), binding, kind) in Self::import(lowerer, items, span)? {
      match claim(declared, &name, span) {
        Ok(()) => {
          lowerer.resolver.symbol_global(&name, span, kind, None);
          lowerer.resolver.namespace.bindings.insert(name, binding);
        }
        Err(error) => lowerer.report(error),
      }
    }

    Ok(())
  }
}
