use super::*;

#[derive(clap::Parser)]
pub(crate) struct Add {
  #[arg(
    help = "Add the package at <ADDRESS>, for git",
    value_name = "ADDRESS"
  )]
  from: String,
  #[arg(
    help = "Import it as <NAME>, if its address ends in something else",
    long,
    value_name = "NAME"
  )]
  name: Option<PackageName>,
  #[arg(
    help = "Take the version with the tag <VERSION>, not the newest",
    long,
    value_name = "VERSION"
  )]
  version: Option<String>,
}

impl Add {
  pub(crate) fn run(self) -> Result {
    let Self {
      from,
      name,
      version,
    } = self;

    let folder = Utf8PathBuf::new();

    let manifest = Manifest::open(&folder)?;

    let name = match name {
      None => PackageName::from_address(&from)?,
      Some(name) => name,
    };

    let repository = Repository::clone(&from)?;

    let version = match version {
      None => repository.latest()?,
      Some(version) => Some(version),
    };

    let requirement = Requirement {
      commit: repository.commit(version.as_deref())?,
      from,
      version,
    };

    let manifest = manifest.with(&name, &requirement)?;

    Installation::new(folder.clone()).install(&manifest)?;

    manifest.save(&folder)?;

    println!("added {name} {}", requirement.label());

    Ok(())
  }
}
