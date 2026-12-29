use super::*;

pub(crate) fn test() -> Package {
  Package::new("fy/test", include_str!("test.fy"))
}
