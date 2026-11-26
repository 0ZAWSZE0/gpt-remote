pub mod config;
pub mod descriptor;
pub mod instance;
pub mod security;
pub mod server;

#[path = "../../../packages/operations-protocol/generated/rust/operations_contract.rs"]
pub mod operations_contract;

pub use server::run;
