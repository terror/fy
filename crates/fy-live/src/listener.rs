use super::*;

#[derive(Debug)]
pub(crate) struct Listener {
  path: Utf8PathBuf,
  port: u16,
  stopped: Arc<AtomicBool>,
}

impl Drop for Listener {
  fn drop(&mut self) {
    self.stopped.store(true, atomic::Ordering::Relaxed);

    TcpStream::connect((Ipv4Addr::LOCALHOST, self.port)).ok();

    fs::remove_file(&self.path).ok();
  }
}

impl Listener {
  const MAX_SECRET: u64 = 1 << 7;

  fn accept(
    mut stream: TcpStream,
    id: usize,
    secret: &str,
    messages: Sender<Message>,
  ) -> io::Result<()> {
    stream.set_read_timeout(Some(TIMEOUT))?;

    let mut line = Vec::new();

    BufReader::new(Read::by_ref(&mut stream).take(Self::MAX_SECRET))
      .read_until(b'\n', &mut line)?;

    if line.strip_suffix(b"\n") != Some(secret.as_bytes()) {
      return Ok(());
    }

    stream.set_read_timeout(None)?;
    stream.write_all(b"\n")?;

    let (events, requests) = bridge(stream)?;

    Peer::join(id, events, requests, messages);

    Ok(())
  }

  pub(crate) fn bind(
    path: &Utf8Path,
    messages: Sender<Message>,
  ) -> Result<Self> {
    if path.exists() {
      ensure!(
        Address::load(path)?.connect().is_err(),
        error::InUse { path }
      );

      fs::remove_file(path).context(error::Write { path })?;
    }

    let listener =
      TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).context(error::Listen)?;

    let port = listener.local_addr().context(error::Listen)?.port();

    let address = Address::new(port)?;

    address.store(path)?;

    let stopped = Arc::new(AtomicBool::new(false));

    let guard = Self {
      path: path.into(),
      port,
      stopped: stopped.clone(),
    };

    thread::spawn(move || {
      for (id, stream) in listener.incoming().enumerate() {
        if stopped.load(atomic::Ordering::Relaxed) {
          return;
        }

        let Ok(stream) = stream else {
          continue;
        };

        let messages = messages.clone();

        let secret = address.secret.clone();

        thread::spawn(move || {
          Self::accept(stream, id, &secret, messages).ok();
        });
      }
    });

    Ok(guard)
  }
}
