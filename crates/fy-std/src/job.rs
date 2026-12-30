use super::*;

pub(crate) struct Job {
  child: Child,
  is_open: bool,
  output: Receiver<Option<String>>,
  text: String,
}

impl Job {
  const CHUNK: usize = 1 << 13;
  const PENDING: usize = 1 << 6;

  fn forward(mut reader: PipeReader, output: &SyncSender<Option<String>>) {
    let mut bytes = Vec::new();

    let mut chunk = [0; Self::CHUNK];

    loop {
      let count = match reader.read(&mut chunk) {
        Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
        Err(_) => return,
        Ok(count) => count,
      };

      bytes.extend_from_slice(&chunk[..count]);

      let (length, is_text) = match str::from_utf8(&bytes) {
        Err(error) => (
          error.valid_up_to(),
          error.error_len().is_none() && count > 0,
        ),
        Ok(text) => (text.len(), true),
      };

      let rest = bytes.split_off(length);

      let text = String::from_utf8(mem::replace(&mut bytes, rest)).unwrap();

      if output.send(Some(text)).is_err() || count == 0 && is_text {
        return;
      }

      if !is_text {
        output.send(None).ok();
        return;
      }
    }
  }

  pub(crate) fn is_running(&mut self) -> Result<bool, String> {
    self.receive()?;

    Ok(self.is_open || !self.text.is_empty() || self.wait()?.is_none())
  }

  pub(crate) fn read(&mut self) -> Result<String, String> {
    self.receive()?;

    Ok(mem::take(&mut self.text))
  }

  fn receive(&mut self) -> Result<(), String> {
    while self.is_open {
      match self.output.try_recv() {
        Err(TryRecvError::Disconnected) => self.is_open = false,
        Err(TryRecvError::Empty) => break,
        Ok(None) => {
          return Err("the command wrote something that isn't text".into());
        }
        Ok(Some(text)) => self.text.push_str(&text),
      }
    }

    Ok(())
  }

  pub(crate) fn start(mut command: Command, input: String) -> io::Result<Self> {
    let (reader, writer) = io::pipe()?;

    #[cfg(unix)]
    command.process_group(0);

    let mut child = command
      .stdin(Stdio::piped())
      .stdout(writer.try_clone()?)
      .stderr(writer)
      .spawn()?;

    drop(command);

    let mut stdin = child.stdin.take().unwrap();

    thread::spawn(move || stdin.write_all(input.as_bytes()));

    let (sender, output) = mpsc::sync_channel(Self::PENDING);

    thread::spawn(move || Self::forward(reader, &sender));

    Ok(Self {
      child,
      is_open: true,
      output,
      text: String::new(),
    })
  }

  pub(crate) fn status(&mut self) -> Result<Option<i32>, String> {
    Ok(self.wait()?.and_then(|status| status.code()))
  }

  pub(crate) fn stop(&mut self) -> Result<(), String> {
    self.receive().ok();

    if self.is_open || self.wait()?.is_none() {
      kill(&mut self.child)
        .map_err(|error| format!("the command can't be stopped: {error}"))?;

      self.is_open = false;
    }

    Ok(())
  }

  fn wait(&mut self) -> Result<Option<ExitStatus>, String> {
    self
      .child
      .try_wait()
      .map_err(|error| format!("the command can't be followed: {error}"))
  }
}

#[cfg(unix)]
fn kill(child: &mut Child) -> io::Result<()> {
  match kill_process_group(Pid::from_child(child), Signal::KILL) {
    Err(Errno::SRCH) => Ok(()),
    result => Ok(result?),
  }
}

#[cfg(not(unix))]
fn kill(child: &mut Child) -> io::Result<()> {
  child.kill()
}
