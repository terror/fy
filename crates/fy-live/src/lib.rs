#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;

use {
  address::Address,
  camino::{Utf8Path, Utf8PathBuf},
  current::Current,
  functions::bridge,
  fy_runtime::{
    Context, Entry, Handle, Interrupt, Kind, Monitor, Restart, Scope, Vm,
  },
  fy_syntax::Diagnostic,
  listener::Listener,
  message::Message,
  output::Output,
  peer::Peer,
  replay::Replay,
  serde::{Deserialize, Serialize, de::DeserializeOwned},
  session::Session,
  snafu::{Backtrace, ResultExt, Snafu, ensure},
  state::State,
  std::{
    cell::{Cell, RefCell},
    fmt::{self, Display, Formatter},
    fs::{self, File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    mem,
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream},
    rc::Rc,
    sync::{
      Arc, Mutex,
      atomic::{self, AtomicBool},
      mpsc::{self, Receiver, Sender},
    },
    thread,
    time::Duration,
  },
  switch::Switch,
};

pub use {
  call::Call,
  client::Client,
  error::Error,
  event::Event,
  functions::{attach, read, record, replay, spawn},
  report::Report,
  request::Request,
};

mod address;
mod call;
mod client;
mod current;
mod error;
mod event;
mod functions;
mod listener;
mod message;
mod output;
mod peer;
mod replay;
mod report;
mod request;
mod session;
mod state;
mod switch;

const TIMEOUT: Duration = Duration::from_secs(5);

type Result<T = (), E = Error> = std::result::Result<T, E>;
