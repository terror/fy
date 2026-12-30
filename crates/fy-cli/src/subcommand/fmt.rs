use super::*;

#[derive(clap::Parser)]
pub(crate) struct Fmt {
  #[arg(help = "Exit with an error if any file is not formatted", long)]
  check: bool,
  #[arg(
    help = "Format <PATH>, a file or a folder",
    required = true,
    value_name = "PATH"
  )]
  paths: Vec<Utf8PathBuf>,
}

impl Fmt {
  fn format(&self, path: &Utf8Path) -> Result {
    let source = filesystem::read_to_string(path)?;

    let formatted = fy_syntax::format(path.as_str(), &source)
      .map_err(|diagnostics| error::Syntax { diagnostics }.build())?;

    if formatted == source {
      return Ok(());
    }

    ensure! {
      !self.check,
      error::Unformatted { path: path.as_str() },
    }

    filesystem::write(path, &formatted)
  }

  pub(crate) fn run(self) -> Result {
    let failures = self
      .paths
      .iter()
      .flat_map(|path| match filesystem::scripts(path) {
        Err(error) => vec![Err(error)],
        Ok(files) => files.iter().map(|file| self.format(file)).collect(),
      })
      .filter_map(Result::err)
      .inspect(print_error)
      .count();

    ensure! {
      failures == 0,
      error::Reported,
    }

    Ok(())
  }
}
