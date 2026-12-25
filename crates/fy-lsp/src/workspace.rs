use super::*;

#[derive(Default)]
pub(crate) struct Workspace {
  pub(crate) documents: BTreeMap<String, Document>,
  pub(crate) roots: Vec<PathBuf>,
}

impl Workspace {
  pub(crate) fn document(&self, path: &Path) -> Option<&Document> {
    self
      .documents
      .iter()
      .find(|(uri, _)| functions::path(uri).as_deref() == Some(path))
      .map(|(_, document)| document)
  }

  pub(crate) fn folder(&self, path: &Path, module: &Module) -> Option<PathBuf> {
    let folder = path.parent()?;

    if functions::forms(module, "export").next().is_none() {
      return Some(folder.into());
    }

    let root = self
      .roots
      .iter()
      .filter(|root| folder.starts_with(root))
      .max_by_key(|root| root.components().count());

    let imports = functions::imports(module).collect::<Vec<&str>>();

    folder
      .ancestors()
      .take_while(|folder| root.is_none_or(|root| folder.starts_with(root)))
      .filter(|folder| {
        imports.iter().all(|import| {
          let path = functions::module_path(folder, import);

          self.document(&path).is_some() || path.is_file()
        })
      })
      .last()
      .or(Some(folder))
      .map(Path::to_path_buf)
  }

  pub(crate) fn read(&self, path: &Path) -> Option<String> {
    match self.document(path) {
      Some(document) => Some(document.source().into()),
      None => fs::read_to_string(path).ok(),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn imports() {
    #[track_caller]
    fn case(files: &[(&str, &str)], expected: &[&str]) {
      let workspace = Workspace {
        documents: files
          .iter()
          .map(|(path, source)| {
            (
              format!("file:///foo/{path}.fy"),
              Document::new((*source).into(), 0),
            )
          })
          .collect(),
        roots: vec!["/foo".into()],
      };

      let (path, source) = files[0];

      let program = Program::new(
        &Parse::new(source).module().unwrap(),
        source.into(),
        Some(Path::new(&format!("/foo/{path}.fy"))),
        &workspace,
      );

      assert_eq!(
        program
          .errors()
          .map(|(_, message, _)| message.as_str())
          .collect::<Vec<&str>>(),
        expected
      );
    }

    case(&[("bar", "(import bar)")], &["`bar` imports itself"]);
    case(
      &[("bar", "(import baz) baz.x"), ("baz", "(import bar)")],
      &["`baz` imports itself"],
    );
    case(
      &[("bar", "(import a/b)"), ("a/b", "(import c)"), ("a/c", "")],
      &["module `c` was not found"],
    );
    case(
      &[("a/b", "(import c)"), ("c", "")],
      &["module `c` was not found"],
    );
    case(&[("a/b", "(export) (import c)"), ("c", "")], &[]);
    case(&[("a/b", "(export) (import c)"), ("a/c", "")], &[]);
    case(
      &[
        ("a/b", "(export) (import c) c.x"),
        ("a/c", ""),
        ("c", "(define x 1) (export x)"),
      ],
      &[],
    );
  }
}
