use super::*;

#[derive(clap::Parser)]
pub(crate) struct Attach {
  #[arg(
    help = "Attach to the program that was started with `--live <FILE>`",
    value_name = "FILE"
  )]
  path: Utf8PathBuf,
}

impl Attach {
  pub(crate) fn run(self) -> Result {
    Repl::new(Client::connect(&self.path)?)?.run()
  }
}
