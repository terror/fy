#[doc = include_str!("../docs/embedding/first-script.md")]
#[doc = include_str!("../docs/embedding/lending.md")]
#[cfg_attr(feature = "std", doc = include_str!("../docs/embedding/limits.md"))]
#[cfg_attr(feature = "live", doc = include_str!("../docs/embedding/live.md"))]
#[cfg_attr(
  feature = "live",
  doc = include_str!("../docs/embedding/recording.md")
)]
pub struct Documentation;
