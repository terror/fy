use super::*;

#[derive(clap::Parser)]
pub(crate) struct Remove {
  #[arg(help = "Remove the package <NAME>", value_name = "NAME")]
  name: PackageName,
}

impl Remove {
  pub(crate) fn run(self) -> Result {
    let folder = Utf8PathBuf::new();

    let manifest = Manifest::open(&folder)?.without(&self.name)?;

    Installation::new(folder.clone()).install(&manifest)?;

    manifest.save(&folder)?;

    println!("removed {}", self.name);

    Ok(())
  }
}
