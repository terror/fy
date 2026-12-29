use super::*;

pub(crate) fn math() -> Package {
  Package::new("fy/math", include_str!("math.fy"))
    .function("float-acos", f64::acos)
    .function("float-asin", f64::asin)
    .function("float-atan", f64::atan2)
    .function("float-cos", f64::cos)
    .function("float-exp", f64::exp)
    .function("float-log", f64::ln)
    .function("float-power", f64::powf)
    .function("float-sin", f64::sin)
    .function("float-tan", f64::tan)
}
