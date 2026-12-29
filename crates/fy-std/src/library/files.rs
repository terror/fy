use super::*;

fn describe<T>(
  path: &str,
  action: &str,
  result: io::Result<T>,
) -> Result<T, String> {
  result.map_err(|error| format!("`{path}` can't be {action}: {error}"))
}

pub fn files() -> Package {
  Package::new("fy/files", include_str!("files.fy"))
    .function("append-file", |path: String, text: String| {
      let result = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&path)
        .and_then(|mut file| file.write_all(text.as_bytes()));

      describe(&path, "written", result)
    })
    .function("copy-file", |from: String, to: String| {
      describe(&from, "copied", fs::copy(&from, &to)).map(|_| ())
    })
    .function("create-folder", |path: String| {
      describe(&path, "made", fs::create_dir_all(&path))
    })
    .function("is-folder", |path: String| Path::new(&path).is_dir())
    .function("is-there", |path: String| Path::new(&path).exists())
    .function("list-folder", |path: String| {
      let names = fs::read_dir(&path).and_then(|entries| {
        entries
          .map(|entry| {
            entry?.file_name().into_string().map_err(|name| {
              io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{} isn't valid text", name.display()),
              )
            })
          })
          .collect::<io::Result<Vec<String>>>()
      });

      describe(&path, "read", names).map(|mut names| {
        names.sort();
        names
      })
    })
    .function("read-file", |path: String| {
      describe(&path, "read", fs::read_to_string(&path))
    })
    .function("remove-path", |path: String| {
      let result =
        if fs::symlink_metadata(&path).is_ok_and(|data| data.is_dir()) {
          fs::remove_dir(&path)
        } else {
          fs::remove_file(&path)
        };

      describe(&path, "removed", result)
    })
    .function("rename-path", |from: String, to: String| {
      describe(&from, "renamed", fs::rename(&from, &to))
    })
    .function("write-file", |path: String, text: String| {
      describe(&path, "written", fs::write(&path, text))
    })
}
