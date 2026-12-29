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
  #[arg(
    help = "Run <PATH>, or start a REPL without it",
    index = 1,
    value_name = "PATH"
  )]
  path: Option<Utf8PathBuf>,
  #[arg(
    conflicts_with = "live",
    help = "Record the run in <FILE>, for `fy replay <FILE>`",
    long,
    requires = "path",
    value_name = "FILE"
  )]
  record: Option<Utf8PathBuf>,
  #[arg(
    help = "Pass <ARGUMENT> to the program",
    index = 2,
    requires = "path",
    value_name = "ARGUMENT"
  )]
  rest: Vec<String>,
  #[command(subcommand)]
  subcommand: Option<Subcommand>,
}

impl Arguments {
  pub(crate) fn run(self) -> Result {
    let Self {
      live,
      path,
      record,
      rest,
      subcommand,
    } = self;

    if let Some(subcommand) = subcommand {
      return subcommand.run();
    }

    let Some(path) = path else {
      let vm = || vm(vec![Utf8PathBuf::new()], fy_std::all(Vec::new()));

      return Repl::new(fy_live::spawn(vm))?.run();
    };

    let source = filesystem::read_to_string(&path)?;

    let folder = path.parent().unwrap_or(Utf8Path::new(""));

    let mut vm = vm(vec![folder.into()], fy_std::all(rest));

    vm.input(io::stdin().lock());

    if let Some(live) = live {
      fy_live::attach(&mut vm, live)?;
    }

    let interrupt = if let Some(record) = record {
      fy_live::record(&mut vm, record)?;

      Some(interrupt()?)
    } else {
      None
    };

    vm.scope(|scope| {
      let run =
        |scope: &mut Scope| scope.run(path.as_str(), &source).map(|_| ());

      match &interrupt {
        Some(interrupt) => scope.interruptible(interrupt, run),
        None => run(scope),
      }
    })?;

    Ok(())
  }
}
