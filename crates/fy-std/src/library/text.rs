use super::*;

pub(crate) fn text() -> Package {
  Package::new("fy/text", include_str!("text.fy"))
    .function("find-text", |text: String, part: String| {
      text
        .find(&part)
        .map(|offset| text[..offset].chars().count())
    })
    .function("fixed-text", |number: f64, decimals: u8| {
      let decimals = usize::from(decimals);
      format!("{number:.decimals$}")
    })
    .function("split-lines", |text: String| {
      text.lines().map(Into::into).collect::<Vec<String>>()
    })
    .function("trim-end", |text: String| text.trim_end().to_string())
    .function("trim-start", |text: String| text.trim_start().to_string())
}
