use super::*;

#[derive(Clone, Default)]
pub(crate) struct Output(Rc<RefCell<Vec<u8>>>);

impl Output {
  const LIMIT: usize = 1 << 18;

  pub(crate) fn clear(&self) {
    self.0.borrow_mut().clear();
  }

  pub(crate) fn text(&self) -> String {
    str::from_utf8(&self.0.borrow()).unwrap().into()
  }
}

impl Write for Output {
  fn flush(&mut self) -> io::Result<()> {
    Ok(())
  }

  fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
    let mut output = self.0.borrow_mut();

    if output.len() + buffer.len() > Self::LIMIT {
      return Err(io::ErrorKind::FileTooLarge.into());
    }

    output.extend_from_slice(buffer);

    Ok(buffer.len())
  }
}
