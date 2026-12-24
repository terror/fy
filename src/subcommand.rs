use super::*;

mod fmt;

#[derive(clap::Subcommand)]
pub(crate) enum Subcommand {
  #[command(about = "Format source files")]
  Fmt(fmt::Fmt),
}

impl Subcommand {
  pub(crate) fn run(self) -> Result {
    match self {
      Self::Fmt(fmt) => fmt.run(),
    }
  }
}
