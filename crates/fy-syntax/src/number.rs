use super::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Number {
  Float(f64),
  Integer(i64),
}

impl Number {
  pub(crate) fn is_number(word: &str) -> bool {
    word
      .strip_prefix(['+', '-'])
      .unwrap_or(word)
      .starts_with(|c: char| c.is_ascii_digit())
  }
}

impl FromStr for Number {
  type Err = SyntaxErrorKind;

  fn from_str(word: &str) -> Result<Self, Self::Err> {
    match word {
      "+inf" => return Ok(Self::Float(f64::INFINITY)),
      "+nan" => return Ok(Self::Float(f64::NAN)),
      "-inf" => return Ok(Self::Float(f64::NEG_INFINITY)),
      _ => {}
    }

    let invalid = || SyntaxErrorKind::InvalidNumber { text: word.into() };

    let is_digits = |text: &str| {
      text.starts_with(|c: char| c.is_ascii_digit())
        && text.chars().all(|c| c.is_ascii_digit() || c == '_')
    };

    let (sign, digits) = match word.strip_prefix('-') {
      Some(digits) => ("-", digits),
      None => ("", word),
    };

    let integer = |digits: &str, radix| {
      i64::from_str_radix(&format!("{sign}{digits}"), radix)
        .map(Self::Integer)
        .map_err(|error| match error.kind() {
          IntErrorKind::NegOverflow | IntErrorKind::PosOverflow => {
            SyntaxErrorKind::NumberRange
          }
          _ => invalid(),
        })
    };

    if let Some(digits) = digits.strip_prefix("0x") {
      return if digits.starts_with(['+', '-']) {
        Err(invalid())
      } else {
        integer(digits, 16)
      };
    }

    let text = digits.replace('_', "");

    if is_digits(digits) {
      return integer(&text, 10);
    }

    let (mantissa, exponent) = match digits.split_once('e') {
      Some((mantissa, exponent)) => (mantissa, Some(exponent)),
      None => (digits, None),
    };

    let valid = match mantissa.split_once('.') {
      Some((integer, fraction)) => is_digits(integer) && is_digits(fraction),
      None => is_digits(mantissa),
    } && exponent.is_none_or(|exponent| {
      is_digits(exponent.strip_prefix(['+', '-']).unwrap_or(exponent))
    });

    if !valid {
      return Err(invalid());
    }

    let value = format!("{sign}{text}")
      .parse::<f64>()
      .map_err(|_| invalid())?;

    if value.is_infinite() {
      return Err(SyntaxErrorKind::NumberRange);
    }

    Ok(Self::Float(value))
  }
}
