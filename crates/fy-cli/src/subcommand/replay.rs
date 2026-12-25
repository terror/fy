use super::*;

#[derive(clap::Parser)]
pub(crate) struct Replay {
  #[arg(
    help = "Replay the program that was run with `--record <FILE>`",
    value_name = "FILE"
  )]
  path: Utf8PathBuf,
}

impl Replay {
  pub(crate) fn run(self) -> Result {
    let mut repl = Repl::new(fy_live::replay(fy_live::read(&self.path)?))?;

    ensure! {
      repl.wait(),
      error::Reported,
    }

    repl.run()
  }
}
