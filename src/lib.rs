#[cfg(doctest)]
mod documentation;

#[doc(inline)]
pub use fy_runtime::*;

#[cfg(feature = "live")]
pub mod live {
  #[doc(inline)]
  pub use fy_live::*;
}
