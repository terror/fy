use super::*;

pub(crate) fn run() -> Result {
  let folder = Utf8PathBuf::new();

  let manifest = Manifest::open(&folder)?;

  match Installation::new(folder).install(&manifest)? {
    None => println!("nothing to do"),
    Some(1) => println!("installed 1 package"),
    Some(count) => println!("installed {count} packages"),
  }

  Ok(())
}
