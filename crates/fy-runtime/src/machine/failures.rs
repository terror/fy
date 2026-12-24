use super::*;

impl Vm {
  pub(super) fn error_value(&mut self, error: &Error) -> Value {
    if let Error::Raised { value, .. } = error {
      return value.value.get();
    }

    let message = error.to_string();

    let message_header = Header::String(message.len());

    let instance = Header::Instance {
      fields: 1,
      structure: Self::ERROR,
    };

    self.reserve(message_header.size() + instance.size());

    let message = self.heap.allocate(Object::String(&message));

    self.heap.allocate(Object::Instance {
      fields: &[message],
      structure: Self::ERROR,
    })
  }

  pub(super) fn locate(&mut self, error: Error, frame: &Frame) -> Error {
    if matches!(
      error,
      Error::OutOfFuel { .. }
        | Error::Raised {
          diagnostic: Some(_),
          ..
        }
        | Error::Syntax { .. }
    ) {
      return error;
    }

    let value = self.error_value(&error);

    let message = match error {
      Error::Raised { message, .. } => message,
      error => error.to_string(),
    };

    let frame = iter::once(frame)
      .chain(self.frames.iter().rev())
      .find(|frame| !self.prototypes[frame.prototype].script.internal)
      .unwrap_or(frame);

    let prototype = &self.prototypes[frame.prototype];

    let diagnostic = Diagnostic::new(
      &prototype.script.name,
      &prototype.script.text,
      prototype.spans[frame.position.previous()],
      &message,
    );

    let value = self.root(value);

    Error::Raised {
      diagnostic: Some(diagnostic.into()),
      message,
      value,
    }
  }

  pub(crate) fn raised(&mut self, value: Value) -> Error {
    let message = match value.unpack() {
      Unpacked::Object(address)
        if let Object::Instance {
          fields,
          structure: Self::ERROR,
        } = self.heap.get(address) =>
      {
        self.display(fields[0], false)
      }
      _ => format!("uncaught {}", self.display(value, true)),
    };

    Error::Raised {
      diagnostic: None,
      message,
      value: self.root(value),
    }
  }
}
