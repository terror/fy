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

  pub(crate) fn files(&self) -> BTreeSet<PathBuf> {
    self
      .roots
      .iter()
      .flat_map(Walk::new)
      .filter_map(Result::ok)
      .filter(|entry| {
        entry.file_type().is_some_and(|kind| kind.is_file())
          && entry.path().extension().is_some_and(|name| name == "fy")
      })
      .map(DirEntry::into_path)
      .collect()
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

    let imports = functions::imports(module)
      .filter(|import| !import.starts_with("fy/"))
      .collect::<Vec<&str>>();

    folder
      .ancestors()
      .take_while(|folder| root.is_none_or(|root| folder.starts_with(root)))
      .filter(|folder| {
        imports
          .iter()
          .all(|import| self.module(folder, import).is_some())
      })
      .last()
      .or(Some(folder))
      .map(Path::to_path_buf)
  }

  pub(crate) fn module(&self, folder: &Path, name: &str) -> Option<PathBuf> {
    [folder.into(), folder.join(".fy")]
      .iter()
      .map(|folder| functions::module_path(folder, name))
      .find(|path| self.document(path).is_some() || path.is_file())
  }

  pub(crate) fn read(&self, path: &Path) -> io::Result<String> {
    match self.document(path) {
      Some(document) => Ok(document.source().into()),
      None => fs::read_to_string(path),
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
          .problems()
          .map(|problem| problem.message.as_str())
          .collect::<Vec<&str>>(),
        expected
      );
    }

    case(
      &[(
        "a",
        "(import fy/test only: [test]) (test \"b\" 1) (add-test 1)",
      )],
      &["`add-test` is not defined"],
    );
    case(&[("bar", "(import bar) bar.x")], &["`bar` imports itself"]);
    case(
      &[("bar", "(import baz) baz.x"), ("baz", "(import bar)")],
      &["`baz` imports itself"],
    );
    case(
      &[
        ("bar", "(import a/b) b.x"),
        ("a/b", "(import c)"),
        ("a/c", ""),
      ],
      &["module `c` was not found"],
    );
    case(
      &[("a/b", "(import c) c.x"), ("c", "")],
      &["module `c` was not found"],
    );
    case(&[("a/b", "(export) (import c as: _c)"), ("c", "")], &[]);
    case(&[("a/b", "(export) (import c as: _c)"), ("a/c", "")], &[]);
    case(
      &[
        (
          "a/b",
          "(export) (import fy/json) (import c as: _c) (json.parse 1) (json.foo)",
        ),
        ("a/c", ""),
      ],
      &["`fy/json` does not export `foo`"],
    );
    case(
      &[("a", "(import b/c) c.x"), (".fy/b/c", "(export)")],
      &["`b/c` does not export `x`"],
    );
    case(
      &[
        (".fy/a/b", "(export) (import a/c as: _c) (import d as: _d)"),
        (".fy/a/c", ""),
        (".fy/d", ""),
      ],
      &[],
    );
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
