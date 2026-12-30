use super::*;

fn command(
  name: &str,
  arguments: Vec<String>,
  folder: Option<String>,
) -> Command {
  let mut command = Command::new(name);

  if let Some(folder) = folder {
    command.current_dir(folder);
  }

  command.args(arguments);

  command
}

fn describe(name: &str, error: &io::Error) -> String {
  format!("`{name}` can't be run: {error}")
}

fn run(
  name: &str,
  arguments: Vec<String>,
  input: String,
  folder: Option<String>,
) -> Result<Output, String> {
  let describe = |error| describe(name, &error);

  let mut child = command(name, arguments, folder)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(describe)?;

  let mut stdin = child.stdin.take().unwrap();

  let writer = thread::spawn(move || stdin.write_all(input.as_bytes()));

  let output = child.wait_with_output().map_err(describe)?;

  match writer.join().unwrap() {
    Err(error) if error.kind() != io::ErrorKind::BrokenPipe => {
      Err(describe(error))
    }
    _ => Ok(output),
  }
}

pub fn process(arguments: Vec<String>) -> Package {
  let jobs = Jobs::default();

  let [read, running, start, status, stop] = [(); 5].map(|()| jobs.clone());

  Package::new("fy/process", include_str!("process.fy"))
    .function("command-running", move |id: usize| {
      running.with(id, Job::is_running)
    })
    .function("command-status", move |id: usize| {
      status.with(id, Job::status)
    })
    .function("exit-process", |code: i32| -> () {
      std::process::exit(code)
    })
    .function("read-arguments", move || arguments.clone())
    .function("read-command", move |id: usize| read.with(id, Job::read))
    .function("read-variable", |name: String| match env::var(&name) {
      Err(VarError::NotPresent) => Ok(None),
      Err(error) => Err(format!("`{name}` can't be read: {error}")),
      Ok(value) => Ok(Some(value)),
    })
    .raw_function("run-command", |scope, arguments| {
      let [command, arguments, input, folder] =
        fy_runtime::arguments(arguments)?;

      let command = scope.extract::<String>(command)?;
      let arguments = scope.extract::<Vec<String>>(arguments)?;
      let input = scope.extract::<String>(input)?;
      let folder = scope.extract::<Option<String>>(folder)?;

      let Output {
        status,
        stderr,
        stdout,
      } = run(&command, arguments, input, folder).map_err(Error::new)?;

      let text = |bytes| {
        String::from_utf8(bytes).map_err(|_| {
          Error::new(format!("`{command}` wrote something that isn't text"))
        })
      };

      let status = scope.value(status.code())?;
      let output = scope.value(text(stdout)?)?;
      let error = scope.value(text(stderr)?)?;

      scope.list(&[status, output, error])
    })
    .function(
      "start-command",
      move |name: String,
            arguments: Vec<String>,
            input: String,
            folder: Option<String>| {
        Job::start(command(&name, arguments, folder), input)
          .map(|job| start.add(job))
          .map_err(|error| describe(&name, &error))
      },
    )
    .function("stop-command", move |id: usize| stop.with(id, Job::stop))
}
