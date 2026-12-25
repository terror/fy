use super::*;

pub(crate) fn comment(source: &str, offset: usize) -> String {
  let start = source[..offset]
    .rfind('\n')
    .map_or(0, |newline| newline + 1);

  let mut lines = source[..start]
    .lines()
    .rev()
    .map_while(|line| line.strip_prefix(';'))
    .map(|line| line.trim_start_matches(';').trim())
    .collect::<Vec<&str>>();

  lines.reverse();

  lines.join("\n")
}

pub(crate) fn forms<'a>(
  module: &'a Module,
  name: &'static str,
) -> impl Iterator<Item = &'a [Datum]> {
  module.data.iter().filter_map(move |datum| {
    let DatumKind::Form(items) = &datum.kind else {
      return None;
    };

    let (head, items) = items.split_first()?;

    (head.kind == DatumKind::Symbol(name.into())).then_some(items)
  })
}

pub(crate) fn imports(module: &Module) -> impl Iterator<Item = &str> {
  forms(module, "import").filter_map(|items| match &items.first()?.kind {
    DatumKind::Symbol(name) if !name.text.starts_with("host/") => {
      Some(name.text.as_str())
    }
    _ => None,
  })
}

pub(crate) fn markdown(signature: &str, description: &str) -> String {
  let code = format!("```fy\n{signature}\n```");

  if description.is_empty() {
    code
  } else {
    format!("{code}\n\n{description}")
  }
}

pub(crate) fn module_path(folder: &Path, module: &str) -> PathBuf {
  folder.join(format!("{module}.fy"))
}

pub(crate) fn path(uri: &str) -> Option<PathBuf> {
  let mut bytes = Vec::new();

  let mut rest = uri.strip_prefix("file://")?.as_bytes();

  while let [first, tail @ ..] = rest {
    if *first == b'%' {
      let digits = str::from_utf8(tail.get(..2)?).ok()?;
      bytes.push(u8::from_str_radix(digits, 16).ok()?);
      rest = &tail[2..];
    } else {
      bytes.push(*first);
      rest = tail;
    }
  }

  Some(String::from_utf8(bytes).ok()?.into())
}

pub(crate) fn uri(path: &Path) -> Option<lsp::Uri> {
  let path = path
    .to_str()?
    .bytes()
    .map(|byte| match byte {
      b'-' | b'.' | b'/' | b'_' | b'~' => char::from(byte).to_string(),
      byte if byte.is_ascii_alphanumeric() => char::from(byte).to_string(),
      byte => format!("%{byte:02X}"),
    })
    .collect::<String>();

  format!("file://{path}").parse::<lsp::Uri>().ok()
}

pub(crate) fn usage(usage: &str) -> String {
  usage.replace("` or `", "\n")
}

pub(crate) fn word(source: &str, offset: usize) -> &str {
  let before = &source[..offset];

  let start = before
    .rfind(|c: char| c.is_whitespace() || "()[]{}\"`',;&@".contains(c))
    .map_or(0, |start| {
      start + before[start..].chars().next().unwrap().len_utf8()
    });

  &before[start..]
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn comments() {
    assert_eq!(
      comment("; foo\n\n; bar\n;; baz\n(define a 1)", 30),
      "bar\nbaz"
    );
  }

  #[test]
  fn uris() {
    let path = PathBuf::from("/foo bar/ō.fy");

    let uri = uri(&path).unwrap();

    assert_eq!(uri.as_str(), "file:///foo%20bar/%C5%8D.fy");
    assert_eq!(super::path(uri.as_str()), Some(path));
    assert_eq!(super::path("untitled:foo"), None);
  }

  #[test]
  fn words() {
    #[track_caller]
    fn case(source: &str, expected: &str) {
      assert_eq!(word(source, source.len()), expected);
    }

    case("", "");
    case("(foo bar.b", "bar.b");
    case("(foo ", "");
  }
}
