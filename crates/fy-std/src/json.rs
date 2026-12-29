use super::*;

pub(crate) struct Json;

impl Json {
  const MAX_DEPTH: usize = 128;

  pub(crate) fn from_handle(
    scope: &mut Scope,
    handle: Handle,
    depth: usize,
  ) -> Result<Value> {
    if depth == Self::MAX_DEPTH {
      return Err(Error::new("the value is nested too deeply for JSON"));
    }

    Ok(match scope.kind(handle) {
      Kind::Boolean => Value::Bool(scope.extract::<bool>(handle)?),
      Kind::Float => {
        let number = scope.extract::<f64>(handle)?;

        serde_json::Number::from_f64(number)
          .map(Value::Number)
          .ok_or_else(|| {
            Error::new(format!(
              "JSON has no number for {}",
              scope.display(handle)
            ))
          })?
      }
      Kind::Integer => Value::from(scope.extract::<i64>(handle)?),
      Kind::List => scope.scope(|scope| {
        scope
          .items(handle)?
          .into_iter()
          .map(|item| Self::from_handle(scope, item, depth + 1))
          .collect::<Result<Vec<Value>>>()
          .map(Value::Array)
      })?,
      Kind::Map => scope.scope(|scope| {
        scope
          .entries(handle)?
          .into_iter()
          .map(|(key, value)| {
            if scope.kind(key) != Kind::String {
              return Err(Error::new(format!(
                "JSON keys are strings, found {}",
                scope.kind(key)
              )));
            }

            Ok((
              scope.extract::<String>(key)?,
              Self::from_handle(scope, value, depth + 1)?,
            ))
          })
          .collect::<Result<serde_json::Map<String, Value>>>()
          .map(Value::Object)
      })?,
      Kind::Nil => Value::Null,
      Kind::String => Value::String(scope.extract::<String>(handle)?),
      kind @ (Kind::Function
      | Kind::Host
      | Kind::Number
      | Kind::Struct
      | Kind::Symbol) => {
        return Err(Error::new(format!("JSON has no way to write a {kind}")));
      }
    })
  }

  pub(crate) fn text(value: &Value, indent: usize) -> Result<String> {
    if indent == 0 {
      return Ok(value.to_string());
    }

    let indent = " ".repeat(indent.min(Self::MAX_DEPTH));

    let mut bytes = Vec::new();

    let mut serializer = Serializer::with_formatter(
      &mut bytes,
      PrettyFormatter::with_indent(indent.as_bytes()),
    );

    serde::Serialize::serialize(value, &mut serializer).map_err(Error::new)?;

    String::from_utf8(bytes).map_err(Error::new)
  }

  pub(crate) fn to_handle<'scope>(
    scope: &mut Scope<'scope, '_>,
    value: &Value,
  ) -> Result<Handle<'scope>> {
    match value {
      Value::Array(items) => scope.escape(|scope| {
        let items = items
          .iter()
          .map(|item| Self::to_handle(scope, item))
          .collect::<Result<Vec<Handle>>>()?;

        scope.list(&items)
      }),
      Value::Bool(value) => scope.value(*value),
      Value::Null => scope.value(()),
      Value::Number(number) => match number.as_i64() {
        Some(integer) => scope.value(integer),
        None => scope.value(number.as_f64()),
      },
      Value::Object(entries) => scope.escape(|scope| {
        let entries = entries
          .iter()
          .map(|(key, value)| {
            Ok((scope.value(key.as_str())?, Self::to_handle(scope, value)?))
          })
          .collect::<Result<Vec<(Handle, Handle)>>>()?;

        scope.map(&entries)
      }),
      Value::String(text) => scope.value(text.as_str()),
    }
  }
}
