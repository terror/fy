use super::*;

#[derive(Default)]
pub(crate) enum Tape {
  #[default]
  Off,
  Play(VecDeque<Entry>),
  Record {
    inside: bool,
    recorder: Box<dyn FnMut(Entry) -> io::Result<()>>,
  },
}

impl Tape {
  pub(crate) fn play(&mut self) -> Option<Result<Entry>> {
    match self {
      Self::Off | Self::Record { .. } => None,
      Self::Play(entries) => {
        Some(entries.pop_front().context(error::RecordingEnd))
      }
    }
  }

  pub(crate) fn record(&mut self, entry: impl FnOnce() -> Entry) -> Result {
    match self {
      Self::Off | Self::Play(_) => Ok(()),
      Self::Record { recorder, .. } => recorder(entry()).context(error::Record),
    }
  }
}
