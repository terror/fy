use super::*;

#[derive(Clone, Debug, Default)]
pub(crate) struct Output(Rc<RefCell<Vec<u8>>>);

impl Output {
  pub(crate) fn text(&self) -> String {
    str::from_utf8(&self.0.borrow()).unwrap().into()
  }
}

impl Write for Output {
  fn flush(&mut self) -> io::Result<()> {
    Ok(())
  }

  fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
    self.0.borrow_mut().write(bytes)
  }
}
