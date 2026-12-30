use super::*;

pub(crate) struct Repository {
  folder: TempDir,
  from: String,
}

impl Repository {
  pub(crate) fn checkout(&self, commit: &Commit) -> Result {
    self.git(&["checkout", "--quiet", "--detach", &commit.to_string()])?;

    Ok(())
  }

  pub(crate) fn clone(from: &str) -> Result<Self> {
    let folder = TempDir::new().context(error::Folder)?;

    let path = Self::path(&folder);

    Self::run(&[
      "clone",
      "--quiet",
      "--no-checkout",
      "--",
      from,
      path.as_str(),
    ])?;

    Ok(Self {
      folder,
      from: from.into(),
    })
  }

  pub(crate) fn commit(&self, version: Option<&str>) -> Result<Commit> {
    let Some(version) = version else {
      return self.git(&["rev-parse", "HEAD"])?.trim().parse();
    };

    let commit = format!("refs/tags/{version}^{{commit}}");

    self
      .git(&["rev-parse", "--quiet", "--verify", &commit])
      .ok()
      .context(error::PackageVersion {
        from: &self.from,
        version,
      })?
      .trim()
      .parse()
  }

  pub(crate) fn copy(&self, name: &PackageName, target: &Utf8Path) -> Result {
    let root = Self::path(&self.folder);

    let mut is_empty = true;

    for entry in ignore::WalkBuilder::new(&root)
      .standard_filters(false)
      .hidden(true)
      .build()
    {
      let entry = entry.context(error::Walk { path: &root })?;

      let Some(path) = Utf8Path::from_path(entry.path()) else {
        continue;
      };

      let relative = path.strip_prefix(&root).unwrap();

      if !name.owns(relative)
        || !entry.file_type().is_some_and(|kind| kind.is_file())
      {
        continue;
      }

      filesystem::create(
        &target.join(relative),
        &filesystem::read_to_string(path)?,
      )?;

      is_empty = false;
    }

    ensure! {
      !is_empty,
      error::PackageFiles {
        from: &self.from,
        name: name.clone(),
      },
    }

    Ok(())
  }

  fn git(&self, arguments: &[&str]) -> Result<String> {
    let folder = Self::path(&self.folder);

    let arguments = ["-C", folder.as_str()]
      .into_iter()
      .chain(arguments.iter().copied())
      .collect::<Vec<&str>>();

    Self::run(&arguments)
  }

  pub(crate) fn latest(&self) -> Result<Option<String>> {
    let tags = self.git(&["tag", "--list"])?;

    Ok(
      tags
        .lines()
        .filter_map(|tag| {
          let version = tag
            .strip_prefix('v')
            .unwrap_or(tag)
            .parse::<Version>()
            .ok()?;

          version.pre.is_empty().then_some((version, tag))
        })
        .max()
        .map(|(_, tag)| tag.into()),
    )
  }

  pub(crate) fn manifest(&self) -> Result<Manifest> {
    Manifest::open(&Self::path(&self.folder))
  }

  fn path(folder: &TempDir) -> Utf8PathBuf {
    Utf8PathBuf::from_path_buf(folder.path().into()).unwrap()
  }

  fn run(arguments: &[&str]) -> Result<String> {
    let output = process::Command::new("git")
      .args([
        "-c",
        "core.autocrlf=false",
        "-c",
        "core.hooksPath=/dev/null",
      ])
      .args(arguments)
      .env("GIT_ALLOW_PROTOCOL", "file:git:http:https:ssh")
      .env("LC_ALL", "C")
      .env_remove("GIT_DIR")
      .env_remove("GIT_INDEX_FILE")
      .env_remove("GIT_WORK_TREE")
      .stdin(Stdio::inherit())
      .output()
      .context(error::GitRun)?;

    let text = |bytes| {
      String::from_utf8(bytes).ok().context(error::Git {
        message: "it wrote something that isn't text",
      })
    };

    ensure! {
      output.status.success(),
      error::Git { message: text(output.stderr)?.trim() },
    }

    text(output.stdout)
  }
}
