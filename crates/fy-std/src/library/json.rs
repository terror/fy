use super::*;

pub(crate) fn json() -> Package {
  Package::new("fy/json", include_str!("json.fy"))
    .raw_function("parse-json", |scope, arguments| {
      let [text] = fy_runtime::arguments(arguments)?;

      let text = scope.extract::<String>(text)?;

      let value = serde_json::from_str::<Value>(&text).map_err(Error::new)?;

      Json::to_handle(scope, &value)
    })
    .raw_function("write-json", |scope, arguments| {
      let [value, indent] = fy_runtime::arguments(arguments)?;

      let indent = scope.extract::<usize>(indent)?;

      let value = Json::from_handle(scope, value, 0)?;

      scope.value(Json::text(&value, indent)?)
    })
}
