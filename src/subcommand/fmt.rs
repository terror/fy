use super::*;

#[derive(clap::Parser)]
pub(crate) struct Fmt {
  #[arg(help = "Exit with an error if any file is not formatted", long)]
  check: bool,
  #[arg(help = "Format <PATH>", required = true, value_name = "PATH")]
  paths: Vec<Utf8PathBuf>,
}

impl Fmt {
  pub(crate) fn run(self) -> Result {
    let Self { check, paths } = self;

    for path in &paths {
      let source = filesystem::read_to_string(path)?;

      let formatted = format(path.as_str(), &source)?;

      if formatted == source {
        continue;
      }

      ensure! {
        !check,
        error::Unformatted { path: path.as_str() },
      }

      filesystem::write(path, &formatted)?;
    }

    Ok(())
  }
}
