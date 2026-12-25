use super::*;

impl Vm {
  const MAX_CALLS: usize = 8;

  pub(crate) fn adopt(&self, error: Error) -> Error {
    match &error {
      Error::Raised { value, .. } if self.store.unroot(value).is_err() => {
        error::Host {
          message: error.to_string(),
        }
        .build()
      }
      _ => error,
    }
  }

  fn callers(&self, frame: &Frame) -> impl Iterator<Item = Frame> {
    iter::once(*frame)
      .chain(self.frames.iter().rev().copied())
      .filter(|frame| {
        self.store.prototypes[frame.prototype].script.origin != Origin::Prelude
      })
  }

  pub(super) fn error_value(&mut self, error: &Error) -> Value {
    if let Error::Raised { value, .. } = error
      && let Ok(value) = self.store.unroot(value)
    {
      return value;
    }

    let message = error.to_string();

    let message_header = Header::String(message.len());

    let instance = Header::Instance {
      fields: 1,
      structure: Self::ERROR,
    };

    self.store.collect(message_header.size() + instance.size());

    let message = self.store.heap.allocate(Object::String(&message));

    self.store.heap.allocate(Object::Instance {
      fields: &[message],
      structure: Self::ERROR,
    })
  }

  pub(super) fn locate(&mut self, error: Error, frame: &Frame) -> Error {
    let error = self.adopt(error);

    if error.is_fatal()
      || matches!(
        error,
        Error::Raised {
          diagnostic: Some(_),
          ..
        } | Error::Syntax { .. }
      )
    {
      return error;
    }

    self.aborted = false;

    let value = self.error_value(&error);

    let message = match error {
      Error::Raised { message, .. } => message,
      error => error.to_string(),
    };

    let origin = self.callers(frame).next().unwrap_or(*frame);

    let prototype = &self.store.prototypes[origin.prototype];

    let diagnostic = Diagnostic::new(
      &prototype.script.name,
      &prototype.script.text,
      prototype.spans[origin.position.previous()],
      &message,
    )
    .notes(self.trace(frame));

    let value = self.store.root(value);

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
        } = self.store.heap.get(address) =>
      {
        match self.store.string_value(fields[0]) {
          None => self.store.excerpt(fields[0], false),
          Some(message) => message.into(),
        }
      }
      _ => format!("uncaught {}", self.store.excerpt(value, true)),
    };

    Error::Raised {
      diagnostic: None,
      message,
      value: self.store.root(value),
    }
  }

  fn trace(&self, frame: &Frame) -> Vec<Note> {
    let mut calls = self.callers(frame).zip(self.callers(frame).skip(1)).map(
      |(callee, caller)| {
        (
          callee.prototype,
          caller.prototype,
          caller.position.previous(),
        )
      },
    );

    let mut traced = calls.by_ref().take(Self::MAX_CALLS).collect::<Vec<(
      PrototypeId,
      PrototypeId,
      Address,
    )>>();

    traced.dedup();

    let more = calls.next().map(|_| Note::More);

    traced
      .into_iter()
      .map(|(callee, caller, position)| {
        let Prototype { script, spans, .. } =
          self.store.prototypes[caller].as_ref();

        Note::Call {
          function: self.store.prototypes[callee].name.clone(),
          name: script.name.clone(),
          source: script.text.clone(),
          span: spans[position],
        }
      })
      .chain(more)
      .collect()
  }
}
