use super::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion(Option<String>);

impl Suggestion {
  pub(crate) fn closest(
    name: &str,
    candidates: impl IntoIterator<Item = String>,
  ) -> Self {
    let length = name.chars().count();

    let limit = length.saturating_sub(1) / 3;

    Self(
      candidates
        .into_iter()
        .filter(|candidate| candidate.chars().count().abs_diff(length) <= limit)
        .map(|candidate| (Self::distance(name, &candidate), candidate))
        .filter(|(distance, _)| (1..=limit).contains(distance))
        .min()
        .map(|(_, candidate)| candidate),
    )
  }

  fn distance(a: &str, b: &str) -> usize {
    let a = a.chars().collect::<Vec<char>>();
    let b = b.chars().collect::<Vec<char>>();

    let mut rows = vec![(0..=b.len()).collect::<Vec<usize>>()];

    for i in 1..=a.len() {
      let mut row = vec![i];

      for j in 1..=b.len() {
        let changed = rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);

        let swapped =
          if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
            rows[i - 2][j - 2] + 1
          } else {
            usize::MAX
          };

        row.push(
          changed
            .min(swapped)
            .min(rows[i - 1][j] + 1)
            .min(row[j - 1] + 1),
        );
      }

      rows.push(row);
    }

    rows[a.len()][b.len()]
  }

  pub fn name(&self) -> Option<&str> {
    self.0.as_deref()
  }
}

impl Display for Suggestion {
  fn fmt(&self, f: &mut Formatter) -> fmt::Result {
    match &self.0 {
      Some(name) => write!(f, ", did you mean `{name}`?"),
      None => Ok(()),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn closest() {
    #[track_caller]
    fn case(name: &str, candidates: &[&str], expected: Option<&str>) {
      assert_eq!(
        Suggestion::closest(
          name,
          candidates.iter().map(|candidate| (*candidate).to_string())
        )
        .name(),
        expected
      );
    }

    case("fooo", &["foo", "bar"], Some("foo"));
    case("ofobar", &["foobar"], Some("foobar"));
    case("fobr", &["foobar"], None);
    case("fobrbar", &["foobar", "fobbar"], Some("fobbar"));
    case("fob", &["foo"], None);
    case("foobar", &["foobar"], None);
    case("", &[], None);
  }

  #[test]
  fn display() {
    assert_eq!(Suggestion(None).to_string(), "");
    assert_eq!(
      Suggestion(Some("foo".into())).to_string(),
      ", did you mean `foo`?"
    );
  }
}
