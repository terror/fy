use super::*;

#[derive(clap::Parser)]
pub(crate) struct Check {
  #[arg(help = "Allow <LINT>", long = "allow", value_name = "LINT")]
  allow: Vec<LintName>,
  #[arg(help = "Deny <LINT>", long = "deny", value_name = "LINT")]
  deny: Vec<LintName>,
  #[arg(help = "Check <PATH>", required = true, value_name = "PATH")]
  paths: Vec<Utf8PathBuf>,
}

impl Check {
  fn check(path: &Utf8Path, levels: &Levels) -> Result<bool> {
    let source = filesystem::read_to_string(path)?;

    let diagnostics = fy_lsp::check(path.as_str(), &source, levels);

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
      .filter(|path| match Self::check(path, &levels) {
        Ok(ok) => !ok,
        Err(error) => {
          print_error(&error);
          true
        }
      })
      .count();

    ensure! {
      failures == 0,
      error::Reported,
    }

    Ok(())
  }
}
