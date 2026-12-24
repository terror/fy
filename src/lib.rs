use {
  header::Header,
  heap::Heap,
  object::Object,
  snafu::{Backtrace, OptionExt, Snafu},
  std::{
    cell::Cell,
    fmt::{self, Display, Formatter},
    marker::PhantomData,
    rc::{Rc, Weak},
    sync::atomic::{self, AtomicU64},
  },
  unpacked::Unpacked,
  value::Value,
};

pub use {
  config::Config, error::Error, from_value::FromValue, handle::Handle,
  into_value::IntoValue, kind::Kind, present::Present, root::Root,
  scope::Scope, vm::Vm,
};

pub type Result<T = (), E = Error> = std::result::Result<T, E>;

mod config;
mod error;
mod from_value;
mod handle;
mod header;
mod heap;
mod into_value;
mod kind;
mod object;
mod present;
mod root;
mod scope;
mod unpacked;
mod value;
mod vm;
