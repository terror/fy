#[cfg(doctest)]
mod documentation;

#[doc(inline)]
pub use fy_runtime::*;

#[cfg(feature = "live")]
pub mod live {
  #[doc(inline)]
  pub use fy_live::*;
}

#[cfg(feature = "std")]
pub mod library {
  #[doc(inline)]
  pub use fy_std::*;
}
