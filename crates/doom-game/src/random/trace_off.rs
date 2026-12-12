//! RNG call tracing compiled out: the no-`std` stand-in for `trace.rs`.
//!
//! Keeps the [`rng_ctx`] guard API so call sites need no `cfg`, but records
//! nothing.

/// RAII guard for an RNG-trace caller label. Without `std` it does nothing.
#[must_use]
pub struct RngCtx {
    _private: (),
}

/// Push a caller-label onto the RNG-trace context stack (a no-op here).
#[inline]
pub const fn rng_ctx(_label: &'static str) -> RngCtx {
    RngCtx { _private: () }
}

/// Record a single draw (a no-op here).
#[inline]
pub(super) const fn rng_trace_record(_retval: u8) {}
