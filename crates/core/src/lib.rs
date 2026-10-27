//! Domain rules of eventually.
//!
//! Everything here is pure functions over plain data and a [`Clock`]: no I/O, and nothing that
//! knows about Cot, Leptos or the database.

mod clock;
pub mod deadline;
pub mod effort;
pub mod order;
pub mod quick_add;

pub use clock::{Clock, FakeClock, SystemClock, today};
