use super::*;

#[derive(clap::Parser)]
pub(crate) struct Test {
  #[arg(
    default_value = ".",
    help = "Run the tests in <PATH>, a file or a folder",
    value_name = "PATH"
  )]
  paths: Vec<Utf8PathBuf>,
}

impl Test {
  fn files(path: &Utf8Path) -> Result<Vec<Utf8PathBuf>> {
    filesystem::scripts(path)?
      .into_iter()
      .filter_map(|file| {
        if path.is_file() {
          return Some(Ok(file));
        }

        match Self::has_tests(&file) {
          Err(error) => Some(Err(error)),
          Ok(has_tests) => has_tests.then_some(Ok(file)),
        }
      })
      .collect()
  }

  fn has_tests(path: &Utf8Path) -> Result<bool> {
    let source = filesystem::read_to_string(path)?;

    let Ok(module) = fy_syntax::parse(path.as_str(), &source) else {
      return Ok(source.contains("fy/test"));
    };

    Ok(module.data.iter().any(|datum| {
      matches!(
        &datum.kind,
        DatumKind::Form(items) if matches!(
          items.as_slice(),
          [head, module, ..] if head.kind == DatumKind::Symbol("import".into())
            && module.kind == DatumKind::Symbol("fy/test".into())
        )
      )
    }))
  }

  pub(crate) fn run(self) -> Result {
    let (mut passed, mut failed) = (0, 0);

    for path in &self.paths {
      for file in Self::files(path)? {
        let folders = file
          .ancestors()
          .skip(1)
          .take_while(|folder| {
            path.as_str() == "." || path.is_file() || folder.starts_with(path)
          })
          .map(Into::into)
          .collect::<Vec<Utf8PathBuf>>();

        let mut report = |name: &str, result: Result| {
          if let Err(error) = result {
            failed += 1;
            println!("fail {file} {name}");
            print_error(&error);
          } else {
            passed += 1;
            println!("pass {file} {name}");
          }
        };

        if let Err(error) = Self::test(&file, folders, &mut report) {
          failed += 1;
          print_error(&error);
        }
      }
    }

    println!("{passed} passed, {failed} failed");

    ensure! {
      failed == 0,
      error::Reported,
    }

    Ok(())
  }

  fn test(
    path: &Utf8Path,
    folders: Vec<Utf8PathBuf>,
    mut report: impl FnMut(&str, Result),
  ) -> Result {
    let source = filesystem::read_to_string(path)?;

    let tests = Tests::default();

    let packages = fy_std::all(Vec::new())
      .into_iter()
      .chain([tests.package()])
      .collect();

    vm(folders.into_iter().rev().collect(), packages).scope(|scope| {
      scope.run(path.as_str(), &source)?;

      tests.run(scope, path.as_str(), |name, result| {
        report(name, result.map_err(Into::into));
      });

      Ok(())
    })
  }
}
