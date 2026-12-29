use super::*;

pub(crate) struct Inspector<'a> {
  frames: &'a [Frame],
  store: &'a Store,
}

impl<'a> Inspector<'a> {
  const MAX_CALLS: usize = 8;
  const MAX_SHOWN: usize = 64;

  pub(crate) fn callers(&self, frame: &Frame) -> impl Iterator<Item = Frame> {
    iter::once(*frame)
      .chain(self.frames.iter().rev().copied())
      .filter(|frame| {
        !self.store.prototypes[frame.prototype]
          .script
          .origin
          .is_builtin()
      })
  }

  pub(crate) fn calls(&self, frame: &Frame, depth: usize) -> Vec<Call> {
    let innermost = self.frames.len();

    iter::once((innermost, frame))
      .chain(self.frames.iter().enumerate().rev())
      .filter(|(_, frame)| {
        !self.store.prototypes[frame.prototype]
          .script
          .origin
          .is_builtin()
      })
      .take(Self::MAX_SHOWN)
      .map(|(index, frame)| {
        let prototype = &self.store.prototypes[frame.prototype];

        let script = &prototype.script;

        let function = self.store.roots[frame.base - 1];

        let position =
          prototype.spans[frame.position.previous()].position(&script.text);

        Call {
          frame: *frame,
          function: prototype.name.clone(),
          global: self.store.globals.position(|value| *value == function),
          index,
          name: script.name.clone(),
          position,
          restartable: index >= depth && !prototype.toplevel,
          text: script
            .text
            .lines()
            .nth(position.0 - 1)
            .unwrap_or_default()
            .into(),
          variables: self.variables(frame),
        }
      })
      .collect()
  }

  pub(crate) fn new(frames: &'a [Frame], store: &'a Store) -> Self {
    Self { frames, store }
  }

  pub(crate) fn trace(&self, frame: &Frame) -> Vec<Note> {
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

  pub(crate) fn variables(&self, frame: &Frame) -> Vec<Variable> {
    let prototype = &self.store.prototypes[frame.prototype];

    let position = frame.position.previous().index();

    let mut locals = prototype
      .variables
      .iter()
      .filter(|local| {
        (local.start.index()..local.end.index()).contains(&position)
      })
      .collect::<Vec<&Local>>();

    locals.sort_by_key(|local| cmp::Reverse(local.slot.index()));

    let captured = prototype.free.iter().enumerate().map(|(index, name)| {
      (
        *name,
        Place::Capture {
          capture: CaptureId::new(index),
          closure: frame.base - 1,
        },
      )
    });

    let mut names = BTreeSet::new();

    let mut variables = locals
      .into_iter()
      .map(|local| (local.name, Place::Root(frame.base + local.slot.index())))
      .chain(captured)
      .filter(|(name, _)| names.insert(name.index()))
      .filter_map(|(name, place)| {
        let value = self.store.read(place);

        (value != Value::UNDEFINED).then(|| Variable {
          name: self.store.name(name).into(),
          place,
          value: self.store.excerpt(value, true),
        })
      })
      .collect::<Vec<Variable>>();

    variables.sort_by(|a, b| a.name.cmp(&b.name));

    variables
  }
}
