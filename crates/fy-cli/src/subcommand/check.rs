use super::*;

#[derive(clap::Parser)]
pub(crate) struct Check {
  #[arg(help = "Allow <LINT>", long = "allow", value_name = "LINT")]
  allow: Vec<LintName>,
  #[arg(
    help = "Assume that the program defines <NAME>",
    long = "define",
    value_delimiter = ',',
    value_name = "NAME"
  )]
  define: Vec<String>,
  #[arg(help = "Deny <LINT>", long = "deny", value_name = "LINT")]
  deny: Vec<LintName>,
  #[arg(
    help = "Check <PATH>, a file or a folder",
    required = true,
    value_name = "PATH"
  )]
  paths: Vec<Utf8PathBuf>,
}

impl Check {
  fn check(
    path: &Utf8Path,
    levels: &Levels,
    defined: &[String],
  ) -> Result<bool> {
    let source = filesystem::read_to_string(path)?;

    let diagnostics = fy_lsp::check(path.as_str(), &source, levels, defined);

    for diagnostic in &diagnostics {
      io::stderr()
        .write_all(report(diagnostic, use_color()).as_bytes())
        .ok();
    }

    Ok(
      diagnostics
        .iter()
        .all(|diagnostic| diagnostic.severity == Severity::Warning),
    )
  }

  pub(crate) fn run(self) -> Result {
    let levels = self
      .deny
      .into_iter()
      .map(|lint| (lint.0, Level::Error))
      .chain(self.allow.into_iter().map(|lint| (lint.0, Level::Off)))
      .collect::<Levels>();

    let failures = self
      .paths
      .iter()
      .flat_map(|path| match filesystem::scripts(path) {
        Err(error) => vec![Err(error)],
        Ok(files) => files
          .iter()
          .map(|file| Self::check(file, &levels, &self.define))
          .collect(),
      })
      .filter(|result| match result {
        Err(error) => {
          print_error(error);
          true
        }
        Ok(ok) => !ok,
      })
      .count();

    ensure! {
      failures == 0,
      error::Reported,
    }

    Ok(())
  }
}
