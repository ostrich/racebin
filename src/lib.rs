mod app;
mod upload_storage;

pub mod accounts;
pub mod args;
mod cli;
mod crypto;
pub mod database;
pub mod domain_error;
pub mod folders;
pub mod http;
pub mod instance;
mod languages;
#[doc(hidden)]
pub mod limits;
pub mod pastes;
pub mod time;

pub use app::run;

mod uploads;
