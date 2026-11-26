pub mod config;
pub mod coordinator;
pub mod definition;
pub mod descriptor;
pub mod health;
pub mod instance;
pub mod observation;
pub mod process;
pub mod runtime;
pub mod security;
pub mod server;

#[path = "../../../packages/operations-protocol/generated/rust/operations_contract.rs"]
pub mod operations_contract;

pub use server::run;
