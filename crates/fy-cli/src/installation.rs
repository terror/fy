use super::*;

pub(crate) struct Installation {
  folder: Utf8PathBuf,
}

impl Installation {
  pub(crate) const FOLDER: &str = ".fy";
  const RECORD: &str = ".installed";

  fn fetch(manifest: &Manifest, target: &Utf8Path) -> Result<usize> {
    let needs = |manifest: &Manifest, user: Option<&PackageName>| {
      manifest
        .requirements()
        .map(|(name, requirement)| {
          (name.clone(), requirement.clone(), user.cloned())
        })
        .collect::<Vec<(PackageName, Requirement, Option<PackageName>)>>()
    };

    let mut queue = VecDeque::from(needs(manifest, None));

    let mut chosen =
      BTreeMap::<PackageName, (Commit, Option<PackageName>)>::new();

    while let Some((name, requirement, user)) = queue.pop_front() {
      let Requirement { commit, from, .. } = requirement;

      if let Some((other, first)) = chosen.get(&name) {
        if let (Some(first), Some(second)) = (first, user) {
          ensure! {
            *other == commit,
            error::PackageConflict {
              first: first.clone(),
              name,
              second,
            },
          }
        }

        continue;
      }

      let repository = Repository::clone(&from)?;

      repository.checkout(&commit)?;
      repository.copy(&name, target)?;

      queue.extend(needs(&repository.manifest()?, Some(&name)));

      chosen.insert(name, (commit, user));
    }

    Ok(chosen.len())
  }

  pub(crate) fn install(&self, manifest: &Manifest) -> Result<Option<usize>> {
    let target = self.folder.join(Self::FOLDER);

    let record = filesystem::read_to_string_opt(&target.join(Self::RECORD))?;

    if record.as_ref() == Some(&manifest.source) {
      return Ok(None);
    }

    ensure! {
      record.is_some() || !target.exists(),
      error::Occupied { path: target },
    }

    let tempdir = tempfile::Builder::new()
      .prefix(".fy-")
      .tempdir_in(self.folder.join("."))
      .context(error::Folder)?;

    let new =
      Utf8PathBuf::from_path_buf(tempdir.path().join("packages")).unwrap();

    filesystem::create(&new.join(".gitignore"), "*\n")?;
    filesystem::create(&new.join(Self::RECORD), &manifest.source)?;

    let count = Self::fetch(manifest, &new)?;

    if target.exists() {
      fs::remove_dir_all(&target).context(error::FilesystemWrite {
        path: target.as_str(),
      })?;
    }

    fs::rename(&new, &target).context(error::FilesystemWrite {
      path: target.as_str(),
    })?;

    Ok(Some(count))
  }

  pub(crate) fn new(folder: Utf8PathBuf) -> Self {
    Self { folder }
  }
}
