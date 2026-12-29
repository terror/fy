use super::*;

pub fn time() -> Package {
  Package::new("fy/time", include_str!("time.fy"))
    .function("read-clock", || {
      SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|duration| duration.as_secs_f64())
    })
    .raw_function("pause", |scope, arguments| {
      let [seconds] = fy_runtime::arguments(arguments)?;

      let seconds = scope.extract::<f64>(seconds)?;

      let duration =
        Duration::try_from_secs_f64(seconds).map_err(Error::new)?;

      let start = Instant::now();

      while let Some(remaining) = duration.checked_sub(start.elapsed()) {
        scope.poll()?;

        thread::sleep(remaining.min(Duration::from_millis(50)));
      }

      scope.value(())
    })
}
