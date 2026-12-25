use super::*;

#[derive(Default)]
pub(crate) enum Tape {
  #[default]
  Off,
  Play(VecDeque<Entry>),
  Record(Recorder),
}

impl Tape {
  pub(crate) fn is_inside(&self) -> bool {
    matches!(self, Self::Record(Recorder { inside: true, .. }))
  }

  pub(crate) fn play(&mut self) -> Option<Result<Entry>> {
    match self {
      Self::Off | Self::Record(_) => None,
      Self::Play(entries) => {
        Some(entries.pop_front().context(error::RecordingEnd))
      }
    }
  }

  pub(crate) fn record(&mut self, entry: impl FnOnce() -> Entry) -> Result {
    match self {
      Self::Off | Self::Play(_) => Ok(()),
      Self::Record(recorder) => recorder.record(entry()),
    }
  }
}
