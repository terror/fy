use super::*;

#[derive(Clone)]
pub(crate) struct Session(Rc<State>);

impl Monitor for Session {
  fn pause(
    &self,
    scope: &mut Scope,
    error: &fy_runtime::Error,
    calls: &[fy_runtime::Call],
  ) -> Restart {
    if !self.0.evaluating.get() {
      self.poll(scope);
    }

    if self.0.paused.get() || self.0.peer.borrow().is_none() {
      return Restart::Abort;
    }

    self.0.paused.set(true);

    let restart = self.paused(scope, error, calls);

    self.0.paused.set(false);

    if !self.0.evaluating.get() {
      self.done();
    }

    restart
  }

  fn poll(&self, scope: &mut Scope) {
    while let Ok(message) = self.0.inbox.try_recv() {
      self.handle(scope, message);
    }
  }
}

impl Session {
  fn connect(&self, peer: Peer) {
    self.0.peer.replace(Some(peer));
  }

  fn disconnect(&self, id: usize) {
    if self.is_current(id) {
      self.0.peer.replace(None);
    }
  }

  fn done(&self) {
    self.send(Event::Done {
      paused: self.0.paused.get(),
    });
  }

  fn evaluate<'scope>(
    &self,
    scope: &mut Scope<'scope, '_>,
    context: Context,
    name: &str,
    source: &str,
  ) -> fy_runtime::Result<Handle<'scope>> {
    let Some(peer) = self.0.peer.borrow().clone() else {
      return scope.value(());
    };

    let interrupt = Interrupt::default();

    let switch = peer.switch.clone();

    let outer = switch.replace(interrupt.clone());

    let evaluating = self.0.evaluating.replace(true);

    let result = scope.interruptible(&interrupt, |scope| {
      scope.redirect(Output::new(peer), |scope| {
        scope.evaluate(context, name, source)
      })
    });

    self.0.evaluating.set(evaluating);

    switch.replace(outer);

    result
  }

  fn handle(&self, scope: &mut Scope, message: Message) {
    match message {
      Message::Connect(peer) => self.connect(peer),
      Message::Disconnect(id) => self.disconnect(id),
      Message::Request(id, request) if self.is_current(id) => {
        self.send(Event::Begin);

        match request {
          Request::Abort | Request::Retry(_) | Request::Return { .. } => {
            self.send(Event::Report(Report {
              diagnostics: Vec::new(),
              message: "nothing is paused".into(),
            }));

            self.done();
          }
          Request::Evaluate { name, source, .. } => {
            self.show(scope, Context::Main, &name, &source);
          }
          Request::Interrupt => {}
        }
      }
      Message::Request(..) => {}
    }
  }

  fn is_current(&self, id: usize) -> bool {
    self
      .0
      .peer
      .borrow()
      .as_ref()
      .is_some_and(|peer| peer.id == id)
  }

  pub(crate) fn new(
    inbox: Receiver<Message>,
    listener: Option<Listener>,
  ) -> Self {
    Self(Rc::new(State {
      aborted: Cell::new(false),
      evaluating: Cell::new(false),
      inbox,
      listener,
      paused: Cell::new(false),
      peer: RefCell::new(None),
    }))
  }

  fn paused(
    &self,
    scope: &mut Scope,
    error: &fy_runtime::Error,
    calls: &[fy_runtime::Call],
  ) -> Restart {
    let pause = Event::Pause {
      calls: calls.iter().map(Call::from).collect(),
      report: error.into(),
    };

    self.send(pause.clone());

    while let Ok(message) = self.0.inbox.recv() {
      let request = match message {
        Message::Connect(peer) => {
          self.connect(peer);
          self.send(pause.clone());
          continue;
        }
        Message::Disconnect(id) => {
          self.disconnect(id);

          if self.0.peer.borrow().is_none() {
            return Restart::Abort;
          }

          continue;
        }
        Message::Request(id, request) if self.is_current(id) => request,
        Message::Request(..) => continue,
      };

      self.send(Event::Begin);

      let context =
        |call: usize| calls.get(call).map_or(Context::Main, Context::Call);

      match request {
        Request::Abort => {
          self.0.aborted.set(self.0.evaluating.get());
          return Restart::Abort;
        }
        Request::Evaluate { call, name, source } => {
          self.show(scope, call.map_or(Context::Main, context), &name, &source);
        }
        Request::Interrupt => {}
        Request::Retry(call) => return Restart::Retry(call),
        Request::Return { call, source } => {
          let root = scope.scope(|scope| {
            self
              .evaluate(scope, context(call), "repl", &source)
              .map(|value| scope.root(value))
          });

          match root {
            Err(error) => {
              self.send(Event::Report((&error).into()));
              self.done();
            }
            Ok(root) => return Restart::Return(call, root),
          }
        }
      }
    }

    Restart::Abort
  }

  fn send(&self, event: Event) {
    if let Some(peer) = self.0.peer.borrow().as_ref() {
      peer.send(event);
    }
  }

  pub(crate) fn serve(&self, vm: &mut Vm) {
    while let Ok(message) = self.0.inbox.recv() {
      vm.scope(|scope| self.handle(scope, message));
    }
  }

  fn show(
    &self,
    scope: &mut Scope,
    context: Context,
    name: &str,
    source: &str,
  ) {
    let event =
      scope.scope(|scope| match self.evaluate(scope, context, name, source) {
        Err(_) if self.0.aborted.take() => None,
        Err(error) => Some(Event::Report((&error).into())),
        Ok(value) if scope.kind(value) == Kind::Nil => None,
        Ok(value) => Some(Event::Value(scope.display(value))),
      });

    if let Some(event) = event {
      self.send(event);
    }

    self.done();
  }
}
