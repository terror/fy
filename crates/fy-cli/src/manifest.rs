use super::*;

#[derive(Debug)]
pub(crate) struct Manifest {
  end: usize,
  entries: Entries,
  pub(crate) source: String,
}

impl Manifest {
  pub(crate) const PATH: &str = "packages.fy";

  fn edit(&self, span: Span, text: String) -> Result<Self> {
    let source = Edit { span, text }.apply(&self.source);

    let source = fy_syntax::format(Self::PATH, &source)
      .map_err(|diagnostics| error::Syntax { diagnostics }.build())?;

    Self::parse(Self::PATH, source)
  }

  fn entries(datum: &Datum) -> Result<Vec<(String, Span, &Datum)>, Problem> {
    let DatumKind::Map(items) = &datum.kind else {
      return Err((datum.span, "expected a map".into()));
    };

    items
      .iter()
      .map(|item| match &item.kind {
        DatumKind::Pair {
          key: Key::Symbol(name),
          value: Some(value),
          ..
        } => Ok((name.text.clone(), item.span, value.as_ref())),
        _ => Err((item.span, "expected a name and a value".into())),
      })
      .collect()
  }

  pub(crate) fn get(&self, name: &PackageName) -> Option<&Requirement> {
    self.entries.get(name).map(|(requirement, _)| requirement)
  }

  pub(crate) fn open(folder: &Utf8Path) -> Result<Self> {
    let path = folder.join(Self::PATH);

    let source = filesystem::read_to_string_opt(&path)?;

    Self::parse(path.as_str(), source.unwrap_or_else(|| "{}\n".into()))
  }

  pub(crate) fn parse(path: &str, source: String) -> Result<Self> {
    let module = fy_syntax::parse(path, &source)
      .map_err(|diagnostics| error::Syntax { diagnostics }.build())?;

    Self::read(&module)
      .map(|(end, entries)| Self {
        end,
        entries,
        source: source.clone(),
      })
      .map_err(|(span, message)| {
        error::Syntax {
          diagnostics: vec![Diagnostic::new(
            path,
            &source.into(),
            span,
            &message,
          )],
        }
        .build()
      })
  }

  fn read(module: &Module) -> Result<(usize, Entries), Problem> {
    let [datum] = module.data.as_slice() else {
      let span = module.data.get(1).map(|datum| datum.span);

      return Err((span.unwrap_or_default(), "expected one map".into()));
    };

    let entries = Self::entries(datum)?
      .into_iter()
      .map(|(name, span, value)| {
        let name = name
          .parse::<PackageName>()
          .map_err(|error| (span, error.to_string()))?;

        Ok((name, (Self::requirement(value)?, span)))
      })
      .collect::<Result<Entries, Problem>>()?;

    Ok((datum.span.end - 1, entries))
  }

  fn requirement(datum: &Datum) -> Result<Requirement, Problem> {
    let mut fields = Self::entries(datum)?
      .into_iter()
      .map(|(name, span, value)| match &value.kind {
        DatumKind::String(segments) => match segments.as_slice() {
          [Segment::Text(text)] => Ok((name, (span, text.clone()))),
          _ => Err((value.span, "expected text".into())),
        },
        _ => Err((value.span, "expected text".into())),
      })
      .collect::<Result<BTreeMap<String, (Span, String)>, Problem>>()?;

    let mut take = |name: &str| {
      fields
        .remove(name)
        .ok_or_else(|| (datum.span, format!("`{name}:` is missing")))
    };

    let (span, commit) = take("commit")?;

    let commit = commit
      .parse::<Commit>()
      .map_err(|error| (span, error.to_string()))?;

    let (_, from) = take("from")?;

    let version = take("version").ok().map(|(_, version)| version);

    if let Some((name, (span, _))) = fields.pop_first() {
      return Err((span, format!("`{name}:` means nothing here")));
    }

    Ok(Requirement {
      commit,
      from,
      version,
    })
  }

  pub(crate) fn requirements(
    &self,
  ) -> impl Iterator<Item = (&PackageName, &Requirement)> {
    self
      .entries
      .iter()
      .map(|(name, (requirement, _))| (name, requirement))
  }

  pub(crate) fn save(&self, folder: &Utf8Path) -> Result {
    let path = folder.join(Self::PATH);

    if path.exists() {
      return filesystem::write(&path, &self.source);
    }

    filesystem::create(&path, &self.source)
  }

  pub(crate) fn with(
    &self,
    name: &PackageName,
    requirement: &Requirement,
  ) -> Result<Self> {
    let text = format!("{name}: {requirement}");

    match self.entries.get(name) {
      None => {
        let separator = if self.source[..self.end].ends_with(['\n', '{']) {
          ""
        } else {
          "\n"
        };

        self.edit(Span::new(self.end, self.end), format!("{separator}{text}"))
      }
      Some((_, span)) => self.edit(*span, text),
    }
  }

  pub(crate) fn without(&self, name: &PackageName) -> Result<Self> {
    let (_, span) = self
      .entries
      .get(name)
      .context(error::PackageUnknown { name: name.clone() })?;

    self.edit(*span, String::new())
  }
}

#[cfg(test)]
mod tests {
  use {super::*, indoc::indoc, pretty_assertions::assert_eq};

  const COMMIT: &str = "0123456789012345678901234567890123456789";

  #[test]
  fn edits() {
    let name = |name: &str| name.parse::<PackageName>().unwrap();

    let requirement = |version: Option<&str>| Requirement {
      commit: COMMIT.parse().unwrap(),
      from: "https://foo.com/{bar}".into(),
      version: version.map(Into::into),
    };

    let manifest = Manifest::parse("foo", "{ ; foo\n}".into())
      .unwrap()
      .with(&name("bar"), &requirement(None))
      .unwrap()
      .with(&name("foo"), &requirement(Some("1.0.0")))
      .unwrap()
      .with(&name("foo"), &requirement(Some("2.0.0")))
      .unwrap();

    assert_eq!(
      manifest.requirements().collect::<Vec<_>>(),
      [
        (&name("bar"), &requirement(None)),
        (&name("foo"), &requirement(Some("2.0.0"))),
      ]
    );

    assert_eq!(
      manifest.source,
      indoc! {r#"
        {; foo
         bar: {from: "https://foo.com/\{bar}"
               commit: "0123456789012345678901234567890123456789"}
         foo: {from: "https://foo.com/\{bar}"
               version: "2.0.0"
               commit: "0123456789012345678901234567890123456789"}}
      "#}
    );

    assert_eq!(
      manifest.without(&name("foo")).unwrap().source,
      indoc! {r#"
        {; foo
         bar: {from: "https://foo.com/\{bar}"
               commit: "0123456789012345678901234567890123456789"}}
      "#}
    );

    assert_eq!(
      manifest.without(&name("baz")).unwrap_err().to_string(),
      "`baz` is not in `packages.fy`"
    );
  }

  #[test]
  fn parse_errors() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      assert_eq!(
        Manifest::parse("foo", source.replace("COMMIT", COMMIT))
          .unwrap_err()
          .to_string(),
        expected
      );
    }

    case("", "foo:1:1: expected one map");
    case("{} 1", "foo:1:4: expected one map");
    case("[]", "foo:1:1: expected a map");
    case("{foo:}", "foo:1:2: expected a name and a value");
    case("{Foo: {}}", "foo:1:2: `Foo` can't be the name of a package");
    case("{foo: 1}", "foo:1:7: expected a map");
    case("{foo: {from: 1}}", "foo:1:14: expected text");
    case("{foo: {from: \"a{b}\"}}", "foo:1:14: expected text");
    case("{foo: {from: \"bar\"}}", "foo:1:7: `commit:` is missing");
    case(
      "{foo: {commit: \"bar\"}}",
      "foo:1:8: `bar` is not the full name of a commit",
    );
    case("{foo: {commit: \"COMMIT\"}}", "foo:1:7: `from:` is missing");
    case(
      "{foo: {bar: \"bar\" from: \"baz\" commit: \"COMMIT\"}}",
      "foo:1:8: `bar:` means nothing here",
    );
  }
}
