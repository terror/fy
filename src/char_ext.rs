use super::*;

pub(crate) trait CharExt: Copy {
  fn is_closer(self) -> bool;

  fn is_delimiter(self) -> bool;

  fn is_symbol_character(self) -> bool;

  fn is_trivia(self) -> bool;
}

impl CharExt for char {
  fn is_closer(self) -> bool {
    matches!(self, ')' | ']' | '}')
  }

  fn is_delimiter(self) -> bool {
    self.is_trivia()
      || self.is_closer()
      || Bracket::from_open(self).is_some()
      || matches!(self, '"' | '\'' | '`' | ',')
  }

  fn is_symbol_character(self) -> bool {
    self.is_ascii_alphanumeric()
      || matches!(
        self,
        '_' | '*' | '/' | '?' | '!' | '<' | '>' | '=' | '+' | '-'
      )
  }

  fn is_trivia(self) -> bool {
    matches!(self, ' ' | '\t' | '\n' | '\r' | ';')
  }
}
