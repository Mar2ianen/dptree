//! Native execution bounds. The legacy MaybeSend and MaybeSync names remain
//! available for source compatibility; both now always require thread safety.

use std::{future::Future, pin::Pin};

/// Compatibility alias trait for Send.
pub trait MaybeSend: Send {}
impl<T: Send + ?Sized> MaybeSend for T {}

/// Compatibility alias trait for Sync.
pub trait MaybeSync: Sync {}
impl<T: Sync + ?Sized> MaybeSync for T {}

/// A heap-allocated, pinned, Send future.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;
