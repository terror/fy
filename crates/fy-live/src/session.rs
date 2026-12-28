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

    if self.0.replay.get().is_some()
      || self.0.paused.get()
      || self.0.peer.borrow().is_none()
    {
      return Restart::Abort;
    }

    self.0.paused.set(true);

    let restart = self.paused(
      scope,
      |calls| Event::Pause {
        calls,
        report: error.into(),
      },
      calls,
    );

    self.0.paused.set(false);

    if !self.0.evaluating.get() {
      self.done(scope, &[]);
    }

    restart
  }

  fn poll(&self, scope: &mut Scope) {
    if self.0.replay.get().is_some() {
      return;
    }

    while let Ok(message) = self.0.inbox.try_recv() {
      self.handle(scope, message);
    }
  }

  fn stop(&self, scope: &mut Scope, calls: &[fy_runtime::Call]) {
    let Some(Replay {
      step: Some(step),
      total,
      ..
    }) = self.0.replay.get()
    else {
      return;
    };

    self.travel(None, Some(step), total);

    self.0.paused.set(true);

    self.paused(scope, |calls| Event::Stop { calls, step, total }, calls);

    self.0.paused.set(false);
  }
}

impl Session {
  fn calls(scope: &Scope, calls: &[fy_runtime::Call]) -> Vec<Call> {
    calls.iter().map(|call| Call::new(scope, call)).collect()
  }

  fn connect(&self, peer: Peer) {
    self.0.peer.replace(Some(peer));
  }

  fn context(calls: &[fy_runtime::Call], call: Option<usize>) -> Context<'_> {
    call
      .and_then(|call| calls.get(call))
      .map_or(Context::Main, Context::Call)
  }

  fn disconnect(&self, id: usize) {
    if self.is_current(id) {
      self.0.peer.replace(None);
    }
  }

  fn done(&self, scope: &Scope, calls: &[fy_runtime::Call]) {
    self.send(Event::Done {
      calls: Self::calls(scope, calls),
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

    self.0.aborted.set(false);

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
          Request::Abort
          | Request::Retry(_)
          | Request::Return { .. }
          | Request::Travel(_) => {
            self.refuse(scope, &[], "nothing is paused");
          }
          Request::Evaluate { name, source, .. } => {
            self.show(scope, &[], None, &name, &source);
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
      replay: Cell::new(None),
    }))
  }

  fn paused(
    &self,
    scope: &mut Scope,
    pause: impl Fn(Vec<Call>) -> Event,
    calls: &[fy_runtime::Call],
  ) -> Restart {
    let replay = self.0.replay.get();

    self.send(pause(Self::calls(scope, calls)));

    while let Ok(message) = self.0.inbox.recv() {
      let request = match message {
        Message::Connect(peer) => {
          self.connect(peer);
          self.send(pause(Self::calls(scope, calls)));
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

      match request {
        Request::Abort | Request::Retry(_) | Request::Return { .. }
          if replay.is_some() =>
        {
          self.refuse(scope, calls, "a recording can't change");
        }
        Request::Abort => {
          self.0.aborted.set(self.0.evaluating.get());
          return Restart::Abort;
        }
        Request::Evaluate { call, name, source } => {
          self.show(scope, calls, call, &name, &source);
        }
        Request::Interrupt => {}
        Request::Retry(call) => return Restart::Retry(call),
        Request::Return { call, source } => {
          let root = scope.scope(|scope| {
            self
              .evaluate(
                scope,
                Self::context(calls, Some(call)),
                "repl",
                &source,
              )
              .map(|value| scope.root(value))
          });

          match root {
            Err(error) => {
              self.send(Event::Report((&error).into()));
              self.done(scope, calls);
            }
            Ok(root) => return Restart::Return(call, root),
          }
        }
        Request::Travel(step) => {
          let Some(Replay { total, .. }) = replay else {
            self.refuse(scope, calls, "only a recording can go back");
            continue;
          };

          self.travel(Some(step.clamp(1, total)), None, total);

          return Restart::Abort;
        }
      }
    }

    Restart::Abort
  }

  fn refuse(&self, scope: &Scope, calls: &[fy_runtime::Call], message: &str) {
    self.report(message);
    self.done(scope, calls);
  }

  pub(crate) fn replay(&self, recording: &[Entry]) {
    let Ok(Message::Connect(peer)) = self.0.inbox.recv() else {
      return;
    };

    let switch = peer.switch.clone();

    self.connect(peer);
    self.send(Event::Begin);

    self.travel(None, None, 0);

    let (result, total) = self.rerun(recording, None, &switch);

    if let Err(error) = result {
      self.send(Event::Report((&error).into()));
    }

    if total == 0 {
      self.report("nothing ran in this recording");
      return;
    }

    let mut step = total;

    loop {
      self.travel(Some(1), Some(step), total);

      self.rerun(recording, Some(step), &switch).0.ok();

      let Some(next) = self.0.replay.get().and_then(|replay| replay.next)
      else {
        return;
      };

      step = next;
    }
  }

  fn report(&self, message: &str) {
    self.send(Event::Report(Report {
      diagnostics: Vec::new(),
      message: message.into(),
    }));
  }

  fn rerun(
    &self,
    recording: &[Entry],
    step: Option<u64>,
    switch: &Switch,
  ) -> (fy_runtime::Result, u64) {
    let interrupt = Interrupt::default();

    let outer = switch.replace(interrupt.clone());

    let mut vm = Vm::new();

    vm.output(io::sink());
    vm.attach(self.clone());

    let result = vm.scope(|scope| {
      scope.interruptible(&interrupt, |scope| {
        scope.replay(recording.iter().cloned(), step)
      })
    });

    switch.replace(outer);

    (result, vm.steps())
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
    calls: &[fy_runtime::Call],
    call: Option<usize>,
    name: &str,
    source: &str,
  ) {
    let context = Self::context(calls, call);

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

    self.done(scope, calls);
  }

  fn travel(&self, next: Option<u64>, step: Option<u64>, total: u64) {
    self.0.replay.set(Some(Replay { next, step, total }));
  }
}
