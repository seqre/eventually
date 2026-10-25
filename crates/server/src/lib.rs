//! The eventually server: a Cot project that serves the API and the web app from one binary.

mod api;
pub mod config;
mod project;
mod web;

pub use project::EventuallyProject;
