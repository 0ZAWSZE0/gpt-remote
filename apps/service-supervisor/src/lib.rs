pub mod cancellation;
pub mod config;
pub mod configuration;
pub mod control;
pub mod coordinator;
pub mod definition;
pub mod descriptor;
pub mod gateway_migration;
pub mod gateway_password;
pub mod health;
pub mod instance;
pub mod log_ingest;
pub mod network_readiness;
pub mod notifications;
pub mod observation;
pub mod operation_action;

pub mod operations_package;
pub mod persistence;
pub mod process;
pub mod recovery;
pub mod redaction;
pub mod runtime;
pub mod security;
pub mod server;
pub mod settings;
pub mod stack;
pub mod supervisor_recovery;
pub mod task_scheduler;

#[path = "../../../packages/operations-protocol/generated/rust/operations_contract.rs"]
pub mod operations_contract;

pub use server::run;
