pub mod api;
mod dashboard;
mod database;
// Generated: it passes the database failure through as the API returns it.
#[allow(clippy::result_large_err)]
mod frb_generated;
mod history;
mod local;
mod remote;
