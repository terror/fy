use super::*;

fn position(text: &str, offset: usize) -> usize {
  text[..offset].chars().count()
}

pub(crate) fn regex() -> Package {
  let patterns = Patterns::default();

  let [all, groups, matches, positions, replace, split] =
    [(); 6].map(|()| patterns.clone());

  Package::new("fy/regex", include_str!("regex.fy"))
    .function("regex-all", move |text: String, pattern: String| {
      all.get(&pattern).map(|regex| {
        regex
          .find_iter(&text)
          .map(|found| found.as_str().into())
          .collect::<Vec<String>>()
      })
    })
    .function("regex-groups", move |text: String, pattern: String| {
      groups.get(&pattern).map(|regex| {
        regex.captures(&text).map(|captures| {
          captures
            .iter()
            .map(|group| group.map(|group| group.as_str().into()))
            .collect::<Vec<Option<String>>>()
        })
      })
    })
    .function("regex-matches", move |text: String, pattern: String| {
      matches.get(&pattern).map(|regex| regex.is_match(&text))
    })
    .function("regex-positions", move |text: String, pattern: String| {
      positions.get(&pattern).map(|regex| {
        regex
          .find_iter(&text)
          .map(|found| {
            vec![position(&text, found.start()), position(&text, found.end())]
          })
          .collect::<Vec<Vec<usize>>>()
      })
    })
    .function(
      "regex-replace",
      move |text: String, pattern: String, with: String| {
        replace
          .get(&pattern)
          .map(|regex| regex.replace_all(&text, with.as_str()).into_owned())
      },
    )
    .function("regex-split", move |text: String, pattern: String| {
      split.get(&pattern).map(|regex| {
        regex.split(&text).map(Into::into).collect::<Vec<String>>()
      })
    })
}
