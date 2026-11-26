use crate::operations_contract::GatewayConnectivity;
use std::sync::{Arc, RwLock};

#[derive(Clone)]
pub struct GatewayConnectivityState {
    value: Arc<RwLock<GatewayConnectivity>>,
}

impl GatewayConnectivityState {
    pub fn new(value: GatewayConnectivity) -> Self {
        Self {
            value: Arc::new(RwLock::new(value)),
        }
    }

    pub fn get(&self) -> GatewayConnectivity {
        *self
            .value
            .read()
            .expect("Gateway connectivity lock poisoned")
    }

    pub fn set(&self, value: GatewayConnectivity) {
        *self
            .value
            .write()
            .expect("Gateway connectivity lock poisoned") = value;
    }
}

impl Default for GatewayConnectivityState {
    fn default() -> Self {
        Self::new(GatewayConnectivity::Unknown)
    }
}
