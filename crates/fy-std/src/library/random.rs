use super::*;

pub(crate) fn random() -> Package {
  let seed = Seed::new();

  let (floats, seeds) = (seed.clone(), seed.clone());

  Package::new("fy/random", include_str!("random.fy"))
    .function("next-below", move |limit: u64| match limit {
      0 => Err("there is nothing to choose from"),
      limit => Ok(seed.below(limit)),
    })
    .function("next-float", move || floats.float())
    .function("set-seed", move |number: i64| seeds.set(number))
}
