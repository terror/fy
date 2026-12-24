use super::*;

pub(crate) enum Message {
  Connect(Peer),
  Disconnect(usize),
  Request(usize, Request),
}
