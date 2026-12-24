use super::*;

pub fn format(name: &str, source: &str) -> Result<String, Vec<Diagnostic>> {
  Ok(Printer::new(source).print(parse(name, source)?))
}

pub fn parse(name: &str, source: &str) -> Result<Module, Vec<Diagnostic>> {
  let parse = Parse::new(source);

  if parse.errors.is_empty() {
    return Ok(Lowerer::lower(&parse.root()));
  }

  let source = Arc::<str>::from(source);

  Err(
    parse
      .errors
      .iter()
      .map(|error| Diagnostic::new(name, &source, error.span, &error.kind))
      .collect(),
  )
}

pub(crate) fn unescape(text: &str) -> Option<(char, usize)> {
  let character = text[1..].chars().next()?;

  let unescaped = match character {
    '"' | '\\' | '{' | '}' => character,
    'n' => '\n',
    'r' => '\r',
    't' => '\t',
    'u' => {
      let (digits, _) = text[2..].strip_prefix('{')?.split_once('}')?;

      if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
      }

      let character = char::from_u32(u32::from_str_radix(digits, 16).ok()?)?;

      return Some((character, digits.len() + 4));
    }
    _ => return None,
  };

  Some((unescaped, 2))
}
