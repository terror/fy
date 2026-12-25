use super::*;

pub fn attach(vm: &mut Vm, path: impl AsRef<Utf8Path>) -> Result {
  let (messages, inbox) = mpsc::channel();

  let listener = Listener::bind(path.as_ref(), messages)?;

  vm.attach(Session::new(inbox, Some(listener)));

  Ok(())
}

pub(crate) fn bridge<I, O>(
  stream: TcpStream,
) -> io::Result<(Sender<O>, Receiver<I>)>
where
  I: DeserializeOwned + Send + 'static,
  O: Send + Serialize + 'static,
{
  let reader = BufReader::new(stream.try_clone()?);

  let (sender, outgoing) = mpsc::channel::<O>();

  let (incoming, receiver) = mpsc::channel();

  thread::spawn(move || {
    for line in reader.lines() {
      let Ok(line) = line else {
        return;
      };

      let Ok(message) = serde_json::from_str(&line) else {
        return;
      };

      if incoming.send(message).is_err() {
        return;
      }
    }
  });

  thread::spawn(move || {
    let mut stream = stream;

    for message in outgoing {
      let mut line = serde_json::to_vec(&message).unwrap();

      line.push(b'\n');

      if stream.write_all(&line).is_err() {
        break;
      }
    }

    stream.shutdown(Shutdown::Both).ok();
  });

  Ok((sender, receiver))
}

fn check(path: &Utf8Path) -> Result {
  if !path.is_file() {
    return Ok(());
  }

  let file = File::open(path).context(error::Read { path })?;

  let mut line = Vec::new();

  BufReader::new(file)
    .read_until(b'\n', &mut line)
    .context(error::Read { path })?;

  if !line.is_empty() {
    serde_json::from_slice::<Entry>(&line)
      .context(error::Recording { path })?;
  }

  Ok(())
}

pub fn read(path: impl AsRef<Utf8Path>) -> Result<Vec<Entry>> {
  let path = path.as_ref();

  let text = fs::read_to_string(path).context(error::Read { path })?;

  let complete = text.rfind('\n').map_or("", |end| &text[..end]);

  complete
    .lines()
    .map(|line| serde_json::from_str(line).context(error::Recording { path }))
    .collect()
}

pub fn record(vm: &mut Vm, path: impl AsRef<Utf8Path>) -> Result {
  let path = path.as_ref();

  check(path)?;

  let mut file = File::create(path).context(error::Write { path })?;

  vm.record(move |entry| {
    let mut line = serde_json::to_vec(&entry).unwrap();

    line.push(b'\n');

    file.write_all(&line)
  })?;

  Ok(())
}

pub fn replay(recording: Vec<Entry>) -> Client {
  thread(move |session| session.replay(&recording))
}

pub fn spawn(f: impl FnOnce() -> Vm + Send + 'static) -> Client {
  thread(|session| {
    let mut vm = f();

    vm.attach(session.clone());

    session.serve(&mut vm);
  })
}

fn thread(f: impl FnOnce(Session) + Send + 'static) -> Client {
  let (requests, incoming) = mpsc::channel();

  let (outgoing, events) = mpsc::channel();

  thread::spawn(move || {
    let (messages, inbox) = mpsc::channel();

    Peer::join(0, outgoing, incoming, messages);

    f(Session::new(inbox, None));
  });

  Client { events, requests }
}

#[cfg(test)]
mod tests {
  use {
    super::*, pretty_assertions::assert_eq, std::assert_matches,
    tempfile::TempDir,
  };

  fn call(function: &str, text: &str, variables: &[(&str, &str)]) -> Call {
    Call {
      function: function.into(),
      name: "foo".into(),
      position: (1, 15),
      restartable: true,
      text: text.into(),
      variables: variables
        .iter()
        .map(|(name, value)| ((*name).into(), (*value).into()))
        .collect(),
    }
  }

  fn evaluate(source: &str) -> Request {
    Request::Evaluate {
      call: None,
      name: "foo".into(),
      source: source.into(),
    }
  }

  fn message(message: &str) -> Event {
    Event::Report(Report {
      diagnostics: Vec::new(),
      message: message.into(),
    })
  }

  fn path(tempdir: &TempDir) -> Utf8PathBuf {
    Utf8PathBuf::from_path_buf(tempdir.path().join("foo")).unwrap()
  }

  #[track_caller]
  fn request(client: &Client, request: Request) -> Vec<Event> {
    client.requests.send(request).unwrap();

    let mut events = Vec::new();

    loop {
      match client.events.recv_timeout(TIMEOUT).unwrap() {
        Event::Begin => {}
        Event::Done { .. } => return events,
        event @ (Event::Pause { .. } | Event::Stop { .. }) => {
          events.push(event);
          return events;
        }
        event => events.push(event),
      }
    }
  }

  #[test]
  fn aborted_errors_hide_no_others() {
    let client = spawn(|| {
      let mut vm = Vm::new();

      vm.raw_function("g", |scope, arguments| {
        scope.call(arguments[0], &[]).ok();

        scope.value(())
      })
      .unwrap();

      vm
    });

    request(&client, evaluate("(define (f) (+ 1 nil)) (g f)"));

    assert_eq!(request(&client, Request::Abort), []);

    let events = request(&client, evaluate("(+ 1 nil)"));

    let [Event::Report(report)] = events.as_slice() else {
      panic!("unexpected events: {events:?}");
    };

    assert_eq!(report.message, "foo:1:1: expected number, found nil");
  }

  #[test]
  fn addresses() {
    let tempdir = TempDir::new().unwrap();

    let path = path(&tempdir);

    let mut vm = Vm::new();

    attach(&mut vm, &path).unwrap();

    #[cfg(unix)]
    assert_eq!(
      std::os::unix::fs::PermissionsExt::mode(
        &fs::metadata(&path).unwrap().permissions()
      ) & 0o777,
      0o600
    );

    assert_eq!(
      attach(&mut Vm::new(), &path).unwrap_err().to_string(),
      format!("a running program already uses `{path}`")
    );

    let address = Address::load(&path).unwrap();

    Address {
      secret: "bar".into(),
      ..address
    }
    .connect()
    .unwrap_err();

    drop(vm);

    assert!(!path.exists());

    address.store(&path).unwrap();

    attach(&mut Vm::new(), &path).unwrap();

    fs::write(&path, "bar").unwrap();

    assert_eq!(
      attach(&mut Vm::new(), &path).unwrap_err().to_string(),
      format!("`{path}` doesn't describe a running program")
    );
  }

  #[test]
  fn evaluation() {
    let client = spawn(Vm::new);

    assert_eq!(
      request(&client, evaluate("(print \"foo\\nbar\") (+ 1 2)")),
      [
        Event::Output("foo\n".into()),
        Event::Output("bar\n".into()),
        Event::Value("3".into())
      ]
    );

    assert_eq!(request(&client, evaluate("nil")), []);

    assert_eq!(
      request(&client, Request::Retry(0)),
      [message("nothing is paused")]
    );

    client.requests.send(evaluate("(while true)")).unwrap();

    thread::sleep(Duration::from_millis(50));

    assert_eq!(
      request(&client, Request::Interrupt),
      [message("interrupted")]
    );
  }

  #[test]
  fn interrupting_retries() {
    let client = spawn(Vm::new);

    request(&client, evaluate("(define (f) (+ 1 nil)) (f) 1"));

    request(&client, evaluate("(define (f) (while true))"));

    client.requests.send(Request::Retry(0)).unwrap();

    thread::sleep(Duration::from_millis(50));

    assert_eq!(
      request(&client, Request::Interrupt),
      [message("interrupted")]
    );
  }

  #[test]
  fn pauses() {
    let client = spawn(Vm::new);

    let events =
      request(&client, evaluate("(define (f x) (+ x nil)) (+ 1 (f 2))"));

    let [Event::Pause { calls, report }] = events.as_slice() else {
      panic!("unexpected events: {events:?}");
    };

    assert_eq!(
      calls[0],
      call("f", "(define (f x) (+ x nil)) (+ 1 (f 2))", &[("x", "2")])
    );
    assert_eq!(report.message, "foo:1:15: expected number, found nil");

    assert_eq!(
      request(
        &client,
        Request::Evaluate {
          call: Some(0),
          name: "foo".into(),
          source: "x".into(),
        }
      ),
      [Event::Value("2".into())]
    );

    assert_eq!(request(&client, evaluate("(define (f x) (* x 10))")), []);

    assert_eq!(
      request(&client, Request::Retry(0)),
      [Event::Value("21".into())]
    );

    request(&client, evaluate("(define (f x) (+ x nil)) (+ 1 (f 2))"));

    assert_eq!(
      request(
        &client,
        Request::Return {
          call: 0,
          source: "(+ x 5)".into(),
        }
      ),
      [Event::Value("8".into())]
    );

    request(&client, evaluate("(f 2)"));

    assert_eq!(request(&client, Request::Abort), []);
  }

  #[test]
  fn recordings_replace_only_recordings() {
    let tempdir = TempDir::new().unwrap();

    let path = path(&tempdir);

    record(&mut Vm::new(), &path).unwrap();
    record(&mut Vm::new(), &path).unwrap();

    fs::write(&path, "bar").unwrap();

    assert_eq!(
      record(&mut Vm::new(), &path).unwrap_err().to_string(),
      format!("`{path}` isn't a recording")
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), "bar");
  }

  #[test]
  fn replays() {
    #[track_caller]
    fn case(client: &Client, request: Request, expected: (u64, usize)) {
      let events = super::tests::request(client, request);

      let [Event::Stop { calls, step, total }] = events.as_slice() else {
        panic!("unexpected events: {events:?}");
      };

      assert_eq!(
        (*step, calls[0].position.0, *total),
        (expected.0, expected.1, 3)
      );
    }

    let tempdir = TempDir::new().unwrap();

    let path = path(&tempdir);

    let mut vm = Vm::new();

    vm.function("g", || 5).unwrap();

    record(&mut vm, &path).unwrap();

    vm.scope(|scope| {
      scope
        .run("foo", "(define (f x)\n(+ x nil))\n(f (g))")
        .map(|_| ())
        .unwrap_err()
    });

    OpenOptions::new()
      .append(true)
      .open(&path)
      .unwrap()
      .write_all(b"{")
      .unwrap();

    let client = replay(read(&path).unwrap());

    assert_matches!(client.events.recv().unwrap(), Event::Begin);
    assert_matches!(client.events.recv().unwrap(), Event::Report(_));
    assert_matches!(client.events.recv().unwrap(), Event::Stop { step: 3, .. });

    assert_eq!(
      request(
        &client,
        Request::Evaluate {
          call: Some(0),
          name: "foo".into(),
          source: "x".into(),
        }
      ),
      [Event::Value("5".into())]
    );

    case(&client, Request::Travel(2), (2, 3));
    case(&client, Request::Travel(0), (1, 1));
    case(&client, Request::Travel(9), (3, 2));

    assert_eq!(
      request(&client, Request::Retry(0)),
      [message("a recording can't change")]
    );

    drop(client.requests);

    client.events.recv_timeout(TIMEOUT).unwrap_err();
  }

  #[test]
  fn programs() {
    let tempdir = TempDir::new().unwrap();

    let path = path(&tempdir);

    let host = path.clone();

    let (ready, wait) = mpsc::channel();

    let program = thread::spawn(move || {
      let mut vm = Vm::new();

      attach(&mut vm, &host).unwrap();

      ready.send(()).unwrap();

      vm.scope(|scope| {
        let value = scope
          .run(
            "foo",
            "(define go true)
             (define y 1)
             (define (f x) (+ x y))
             (define n 0)
             (while go (set! n (f 1)))
             n",
          )
          .unwrap();

        scope.extract::<i64>(value).unwrap()
      })
    });

    wait.recv().unwrap();

    let client = Client::connect(&path).unwrap();

    assert_eq!(request(&client, evaluate("(set! y nil)")), []);

    let Event::Pause { calls, .. } =
      client.events.recv_timeout(TIMEOUT).unwrap()
    else {
      panic!("expected a pause");
    };

    assert_eq!(calls[0].variables, [("x".into(), "1".into())]);

    assert_eq!(request(&client, evaluate("(set! y 2) (set! go false)")), []);

    assert_eq!(request(&client, Request::Retry(0)), []);

    assert_eq!(program.join().unwrap(), 3);

    client.events.recv_timeout(TIMEOUT).unwrap_err();

    assert!(!path.exists());
  }
}
