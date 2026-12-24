use super::*;

pub(crate) fn read_to_string(path: &Utf8Path) -> Result<String> {
  fs::read_to_string(path).context(error::FilesystemRead {
    path: path.as_str(),
  })
}

pub(crate) fn write(path: &Utf8Path, contents: &str) -> Result {
  fs::write(path, contents).context(error::FilesystemWrite {
    path: path.as_str(),
  })
}
