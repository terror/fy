use super::*;

fn run(
  command: &str,
  arguments: Vec<String>,
  input: &str,
  folder: Option<String>,
) -> Result<Output, String> {
  let describe = |error| format!("`{command}` can't be run: {error}");

  let mut process = Command::new(command);

  if let Some(folder) = folder {
    process.current_dir(folder);
  }

  let mut child = process
    .args(arguments)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .map_err(describe)?;

  let mut stdin = child.stdin.take().unwrap();

  let input = input.to_string();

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
  Package::new("fy/process", include_str!("process.fy"))
    .function("exit-process", |code: i32| -> () {
      std::process::exit(code)
    })
    .function("read-arguments", move || arguments.clone())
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
      } = run(&command, arguments, &input, folder).map_err(Error::new)?;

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
}
