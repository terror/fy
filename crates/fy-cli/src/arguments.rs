use super::*;

#[derive(clap::Parser)]
#[command(
  about = env!("CARGO_PKG_DESCRIPTION"),
  args_conflicts_with_subcommands = true,
  version,
)]
pub(crate) struct Arguments {
  #[arg(
    help = "Let `fy attach <FILE>` connect while the program runs",
    long,
    requires = "path",
    value_name = "FILE"
  )]
  live: Option<Utf8PathBuf>,
  #[arg(help = "Run <PATH>, or start a REPL without it", value_name = "PATH")]
  path: Option<Utf8PathBuf>,
  #[arg(
    conflicts_with = "live",
    help = "Record the run in <FILE>, for `fy replay <FILE>`",
    long,
    requires = "path",
    value_name = "FILE"
  )]
  record: Option<Utf8PathBuf>,
  #[command(subcommand)]
  subcommand: Option<Subcommand>,
}

impl Arguments {
  pub(crate) fn run(self) -> Result {
    let Self {
      live,
      path,
      record,
      subcommand,
    } = self;

    if let Some(subcommand) = subcommand {
      return subcommand.run();
    }

    match path {
      Some(path) => {
        let source = filesystem::read_to_string(&path)?;

        let directory = path.parent().unwrap_or(Utf8Path::new(""));

        let mut vm = vm(directory);

        vm.input(io::stdin().lock());

        if let Some(live) = live {
          fy_live::attach(&mut vm, live)?;
        }

        if let Some(record) = record {
          fy_live::record(&mut vm, record)?;
        }

        vm.scope(|scope| scope.run(path.as_str(), &source).map(|_| ()))?;

        Ok(())
      }
      None => Repl::new(fy_live::spawn(|| vm(Utf8Path::new(""))))?.run(),
    }
  }
}
