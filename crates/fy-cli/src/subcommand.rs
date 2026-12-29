use super::*;

mod attach;
mod check;
mod fmt;
mod replay;
mod test;

#[derive(clap::Subcommand)]
pub(crate) enum Subcommand {
  #[command(about = "Attach to a running program")]
  Attach(attach::Attach),
  #[command(about = "Look for mistakes without running")]
  Check(check::Check),
  #[command(about = "Format source files")]
  Fmt(fmt::Fmt),
  #[command(about = "Step through a recorded program")]
  Replay(replay::Replay),
  #[command(about = "Run language server over stdio")]
  Server,
  #[command(about = "Run tests")]
  Test(test::Test),
}

impl Subcommand {
  pub(crate) fn run(self) -> Result {
    match self {
      Self::Attach(attach) => attach.run(),
      Self::Check(check) => check.run(),
      Self::Fmt(fmt) => fmt.run(),
      Self::Replay(replay) => replay.run(),
      Self::Server => {
        fy_lsp::run().map_err(|source| error::Server.into_error(source))
      }
      Self::Test(test) => test.run(),
    }
  }
}
