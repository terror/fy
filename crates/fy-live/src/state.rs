use super::*;

pub(crate) struct State {
  pub(crate) aborted: Cell<bool>,
  pub(crate) evaluating: Cell<bool>,
  pub(crate) inbox: Receiver<Message>,
  #[expect(dead_code)]
  pub(crate) listener: Option<Listener>,
  pub(crate) paused: Cell<bool>,
  pub(crate) peer: RefCell<Option<Peer>>,
  pub(crate) replay: Cell<Option<Replay>>,
}
