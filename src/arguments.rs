use super::*;

#[derive(clap::Parser)]
#[command(
  about = env!("CARGO_PKG_DESCRIPTION"),
  args_conflicts_with_subcommands = true,
  version,
)]
pub(crate) struct Arguments {
  #[arg(help = "Run <PATH>, or start a REPL without it", value_name = "PATH")]
  path: Option<Utf8PathBuf>,
  #[command(subcommand)]
  subcommand: Option<Subcommand>,
}

impl Arguments {
  pub(crate) fn run(self) -> Result {
    let Self { path, subcommand } = self;

    if let Some(subcommand) = subcommand {
      return subcommand.run();
    }

    match path {
      Some(path) => {
        let source = filesystem::read_to_string(&path)?;

        let directory = path.parent().unwrap_or(Utf8Path::new(""));

        let mut vm = vm(directory);

        vm.input(io::stdin().lock());

        vm.scope(|scope| scope.run(path.as_str(), &source).map(|_| ()))?;

        Ok(())
      }
      None => repl::run(),
    }
  }
}
