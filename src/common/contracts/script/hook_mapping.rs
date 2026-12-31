use serde::{Deserialize, Serialize};

use crate::common::contracts::hook::HookOperation;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RequestHookMapping(pub HookOperation);
