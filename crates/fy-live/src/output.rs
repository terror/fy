use super::*;

pub(crate) struct Output {
  buffer: Vec<u8>,
  peer: Peer,
}

impl Drop for Output {
  fn drop(&mut self) {
    self.send(self.buffer.len()).ok();
  }
}

impl Output {
  pub(crate) fn new(peer: Peer) -> Self {
    Self {
      buffer: Vec::new(),
      peer,
    }
  }

  fn send(&mut self, length: usize) -> io::Result<()> {
    if length == 0 {
      return Ok(());
    }

    let text = self.buffer.drain(..length).collect::<Vec<u8>>();

    let text = String::from_utf8(text)
      .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;

    self.peer.send(Event::Output(text));

    Ok(())
  }
}

impl Write for Output {
  fn flush(&mut self) -> io::Result<()> {
    self.send(self.buffer.len())
  }

  fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
    self.buffer.extend(buffer);

    let length = self
      .buffer
      .iter()
      .rposition(|byte| *byte == b'\n')
      .map_or(0, |index| index + 1);

    self.send(length)?;

    Ok(buffer.len())
  }
}
