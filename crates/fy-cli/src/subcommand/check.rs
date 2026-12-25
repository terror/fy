use super::*;

#[derive(clap::Parser)]
pub(crate) struct Check {
  #[arg(help = "Check <PATH>", required = true, value_name = "PATH")]
  paths: Vec<Utf8PathBuf>,
}

impl Check {
  fn check(path: &Utf8Path) -> Result<bool> {
    let source = filesystem::read_to_string(path)?;

    let diagnostics = fy_lsp::check(path.as_str(), &source);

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
    let failures = self
      .paths
      .iter()
      .filter(|path| match Self::check(path) {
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
