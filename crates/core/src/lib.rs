//! Domain rules of eventually.
//!
//! Everything here is pure functions over plain data and a [`Clock`]: no I/O, and nothing that
//! knows about Cot, Leptos or the database.

mod clock;
pub mod deadline;
pub mod effort;
pub mod free_time;
pub mod margin;
pub mod notifications;
pub mod order;
pub mod pacing;
pub mod quick_add;
pub mod ranking;
pub mod recurrence;
pub mod statistics;
pub mod timer;

pub use clock::{Clock, Days, FakeClock, SystemClock};
