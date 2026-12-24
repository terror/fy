use super::*;

#[derive(clap::Parser)]
#[command(about = env!("CARGO_PKG_DESCRIPTION"), version)]
pub(crate) struct Arguments {
  #[command(subcommand)]
  subcommand: Subcommand,
}

impl Arguments {
  pub(crate) fn run(self) -> Result {
    self.subcommand.run()
  }
}
