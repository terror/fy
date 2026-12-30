use super::*;

pub(crate) fn create(path: &Utf8Path, contents: &str) -> Result {
  let create = || {
    fs::create_dir_all(path.parent().unwrap())?;
    fs::write(path, contents)
  };

  create().context(error::FilesystemWrite {
    path: path.as_str(),
  })
}

pub(crate) fn read_to_string(path: &Utf8Path) -> Result<String> {
  fs::read_to_string(path).context(error::FilesystemRead {
    path: path.as_str(),
  })
}

pub(crate) fn read_to_string_opt(path: &Utf8Path) -> Result<Option<String>> {
  match fs::read_to_string(path) {
    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
    result => result.map(Some).context(error::FilesystemRead {
      path: path.as_str(),
    }),
  }
}

fn replace(path: &Utf8Path, contents: &str) -> io::Result<()> {
  let path = path.canonicalize_utf8()?;

  let permissions = File::options()
    .write(true)
    .open(&path)?
    .metadata()?
    .permissions();

  let mut file = NamedTempFile::new_in(path.parent().unwrap())?;

  file.write_all(contents.as_bytes())?;
  file.as_file().set_permissions(permissions)?;
  file.as_file().sync_all()?;
  file.persist(path)?;

  Ok(())
}

pub(crate) fn scripts(path: &Utf8Path) -> Result<Vec<Utf8PathBuf>> {
  if !path.is_dir() {
    return Ok(vec![path.into()]);
  }

  let mut files = Vec::new();

  for entry in ignore::WalkBuilder::new(path)
    .sort_by_file_path(Path::cmp)
    .build()
  {
    let entry = entry.context(error::Walk { path })?;

    let Some(file) = Utf8Path::from_path(entry.path()) else {
      continue;
    };

    if file.extension() == Some("fy") && file.is_file() {
      files.push(file.strip_prefix(".").unwrap_or(file).into());
    }
  }

  Ok(files)
}

pub(crate) fn write(path: &Utf8Path, contents: &str) -> Result {
  replace(path, contents).context(error::FilesystemWrite {
    path: path.as_str(),
  })
}

#[cfg(all(test, unix))]
mod tests {
  use {
    super::*,
    std::os::unix::fs::{PermissionsExt, symlink},
    tempfile::TempDir,
  };

  #[test]
  fn write_replaces_the_file() {
    let tempdir = TempDir::new().unwrap();

    let root = Utf8Path::from_path(tempdir.path()).unwrap();

    let [foo, bar, link] = ["foo", "bar", "link"].map(|name| root.join(name));

    fs::write(&foo, "foo").unwrap();
    fs::set_permissions(&foo, fs::Permissions::from_mode(0o750)).unwrap();
    fs::hard_link(&foo, &bar).unwrap();
    symlink(&foo, &link).unwrap();

    write(&link, "baz").unwrap();

    assert_eq!(fs::read_link(&link).unwrap(), foo);
    assert_eq!(fs::read_to_string(&foo).unwrap(), "baz");
    assert_eq!(fs::read_to_string(&bar).unwrap(), "foo");
    assert_eq!(
      fs::metadata(&foo).unwrap().permissions().mode() & 0o777,
      0o750
    );
    assert_eq!(fs::read_dir(root).unwrap().count(), 3);
  }
}
