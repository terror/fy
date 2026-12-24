use super::*;

#[derive(Clone)]
pub(crate) struct Peer {
  pub(crate) events: Sender<Event>,
  pub(crate) id: usize,
  pub(crate) switch: Switch,
}

impl Peer {
  pub(crate) fn join(
    id: usize,
    events: Sender<Event>,
    requests: Receiver<Request>,
    messages: Sender<Message>,
  ) {
    let switch = Switch::default();

    let peer = Self {
      events,
      id,
      switch: switch.clone(),
    };

    if messages.send(Message::Connect(peer)).is_err() {
      return;
    }

    thread::spawn(move || {
      for request in requests {
        if request == Request::Interrupt {
          switch.trigger();
        } else if messages.send(Message::Request(id, request)).is_err() {
          return;
        }
      }

      switch.close();

      messages.send(Message::Disconnect(id)).ok();
    });
  }

  pub(crate) fn send(&self, event: Event) {
    self.events.send(event).ok();
  }
}
