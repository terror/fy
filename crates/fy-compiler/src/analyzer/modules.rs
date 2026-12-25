use super::*;

impl<E: Environment> Analyzer<'_, E> {
  pub(super) fn export(&mut self, items: &[Datum]) -> Result<ExpressionKind> {
    for datum in items {
      let DatumKind::Symbol(name) = &datum.kind else {
        return Self::malformed(CoreForm::Export, datum.span);
      };

      let Some(binding) = self.resolver.namespace.bindings.get(name) else {
        return Self::fail(self.resolver.undefined(name), datum.span);
      };

      let predicate = matches!(binding, Binding::Structure(_))
        .then(|| name.append("?"))
        .filter(|name| self.resolver.namespace.bindings.contains_key(name));

      self.resolver.occurrence(name, datum.span, false);

      self.resolver.namespace.exports.insert(name.clone());
      self.resolver.namespace.exports.extend(predicate);
    }

    Ok(ExpressionKind::Constant(Literal::Nil))
  }

  pub(super) fn exported(
    &mut self,
    module: &str,
    name: &str,
    span: Span,
  ) -> Result<Binding> {
    let namespace =
      self.resolver.environment.import(module).unwrap_or_default();

    if namespace.exports.contains(&name.into()) {
      Ok(Self::imported(&namespace.bindings[&name.into()]))
    } else {
      Self::fail(Self::not_exported(module, name, &namespace), span)
    }
  }

  pub(super) fn import(
    &mut self,
    items: &[Datum],
    span: Span,
  ) -> Result<Vec<Import>> {
    let malformed = |span| {
      Self::error(
        CompileErrorKind::Malformed {
          usage: CoreForm::Import.usage(),
        },
        span,
      )
    };

    let Some((
      Datum {
        kind: DatumKind::Symbol(path),
        span: path_span,
      },
      options,
    )) = items.split_first()
    else {
      return Err(malformed(span));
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
          _ => return Err(malformed(option.span)),
        },
        _ => return Err(malformed(option.span)),
      }
    }

    if let Some(host) = path.strip_prefix("host/") {
      if only.is_some() {
        return Err(malformed(span));
      }

      let binding = Binding::Global {
        assignable: false,
        index: self.resolver.environment.host(host),
      };

      return Ok(vec![((name, *path_span), binding, SymbolKind::Variable)]);
    }

    let namespace = match self.resolver.environment.import(path) {
      Ok(namespace) => Some(namespace),
      Err(failure) => {
        self.failures.push((*path_span, failure));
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

    self.imported_names(path, only, namespace.as_ref())
  }

  pub(super) fn imported(binding: &Binding) -> Binding {
    match binding {
      Binding::Global { index, .. } => Binding::Global {
        assignable: false,
        index: *index,
      },
      binding => binding.clone(),
    }
  }

  fn imported_names(
    &mut self,
    path: &str,
    names: &[Datum],
    namespace: Option<&Namespace>,
  ) -> Result<Vec<Import>> {
    names
      .iter()
      .map(|datum| {
        let DatumKind::Symbol(name) = &datum.kind else {
          return Self::malformed(CoreForm::Import, datum.span);
        };

        let binding = match namespace {
          Some(namespace)
            if namespace.exports.contains(&name.text.as_str().into()) =>
          {
            Self::imported(&namespace.bindings[&name.text.as_str().into()])
          }
          Some(namespace) => {
            return Self::fail(
              Self::not_exported(path, &name.text, namespace),
              datum.span,
            );
          }
          None => Binding::Global {
            assignable: false,
            index: self.resolver.environment.global(&name.text),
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

  fn not_exported(
    module: &str,
    name: &str,
    namespace: &Namespace,
  ) -> CompileErrorKind {
    CompileErrorKind::NotExported {
      module: module.into(),
      name: name.into(),
      suggestion: Suggestion::closest(
        name,
        namespace.exports.iter().map(Name::to_string),
      ),
    }
  }
}
