use {super::*, std::fmt::Write as _};

#[derive(Debug, Deserialize, Serialize)]
pub(crate) struct Address {
  pub(crate) port: u16,
  pub(crate) secret: String,
}

impl Address {
  pub(crate) fn connect(&self) -> io::Result<TcpStream> {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, self.port))?;

    writeln!(stream, "{}", self.secret)?;

    let mut answer = [0];

    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.read_exact(&mut answer)?;
    stream.set_read_timeout(None)?;

    Ok(stream)
  }

  pub(crate) fn load(path: &Utf8Path) -> Result<Self> {
    let text = fs::read_to_string(path).context(error::Read { path })?;

    serde_json::from_str(&text).context(error::Address { path })
  }

  pub(crate) fn new(port: u16) -> Result<Self> {
    let mut secret = [0; 32];

    getrandom::fill(&mut secret)
      .map_err(io::Error::from)
      .context(error::Secret)?;

    let mut text = String::new();

    for byte in secret {
      write!(text, "{byte:02x}").unwrap();
    }

    Ok(Self { port, secret: text })
  }

  pub(crate) fn store(&self, path: &Utf8Path) -> Result {
    let mut options = OpenOptions::new();

    options.create_new(true).write(true);

    #[cfg(unix)]
    options.mode(0o600);

    let mut file = options.open(path).context(error::Write { path })?;

    let text = serde_json::to_string(self).unwrap();

    writeln!(file, "{text}").context(error::Write { path })
  }
}
