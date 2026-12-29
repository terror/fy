use super::*;

fn part(path: Option<&OsStr>) -> Option<String> {
  path.and_then(OsStr::to_str).map(Into::into)
}

pub(crate) fn path() -> Package {
  Package::new("fy/path", include_str!("path.fy"))
    .function("join-path", |a: String, b: String| {
      Path::new(&a).join(b).to_str().map(String::from)
    })
    .function("path-extension", |path: String| {
      part(Path::new(&path).extension())
    })
    .function("path-folder", |path: String| {
      part(Path::new(&path).parent().map(Path::as_os_str))
    })
    .function("path-name", |path: String| {
      part(Path::new(&path).file_name())
    })
    .function("path-stem", |path: String| {
      part(Path::new(&path).file_stem())
    })
}
