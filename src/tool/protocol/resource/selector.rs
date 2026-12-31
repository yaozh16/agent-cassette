//! Resource-bearing fields in the E2B Process and Filesystem RPCs.
use crate::common::helpers::error::{Error, Result};
use serde_json::Value;

#[derive(Clone, Copy)]
pub(super) struct Field {
    pub kind: &'static str,
    json: &'static str,
    proto: &'static [u32],
}
const START: Field = Field {
    kind: "pid",
    json: "/event/start/pid",
    proto: &[1, 1, 1],
};
const PROCESS: Field = Field {
    kind: "pid",
    json: "/process/pid",
    proto: &[1, 1],
};
const INPUT: Field = Field {
    kind: "pid",
    json: "/start/process/pid",
    proto: &[1, 1, 1],
};
const WATCHER: Field = Field {
    kind: "watcher",
    json: "/watcherId",
    proto: &[1],
};
pub(super) fn fields(path: &str) -> (Option<Field>, Option<Field>) {
    let Some((service, method)) = path.split('?').next().and_then(|p| p.rsplit_once('/')) else {
        return (None, None);
    };
    match (service, method) {
        ("/process.Process" | "/legacyprocess.Process", "Start") => (None, Some(START)),
        (
            "/process.Process" | "/legacyprocess.Process",
            "Connect" | "SendInput" | "CloseStdin" | "Update" | "SendSignal",
        ) => (Some(PROCESS), None),
        ("/process.Process" | "/legacyprocess.Process", "StreamInput") => (Some(INPUT), None),
        ("/filesystem.Filesystem", "CreateWatcher") => (None, Some(WATCHER)),
        ("/filesystem.Filesystem", "GetWatcherEvents" | "RemoveWatcher") => (Some(WATCHER), None),
        _ => (None, None),
    }
}
impl Field {
    pub fn visit(
        self,
        bytes: &[u8],
        json: bool,
        replacement: Option<&str>,
    ) -> Result<(Option<String>, Vec<u8>)> {
        if !json {
            let mut value = None;
            let out = super::protobuf::visit(bytes, self.proto, replacement, &mut value)?;
            return Ok((value, out));
        }
        let mut msg: Value = serde_json::from_slice(bytes)?;
        let pointer = if self.kind == "watcher" && msg.get("watcher_id").is_some() {
            "/watcher_id"
        } else {
            self.json
        };
        let Some(field) = msg.pointer_mut(pointer) else {
            return Ok((None, bytes.to_vec()));
        };
        let original = field
            .as_str()
            .map(str::to_owned)
            .or_else(|| field.as_u64().map(|id| id.to_string()))
            .ok_or_else(|| Error::Invalid("invalid E2B resource ID".into()))?;
        if let Some(id) = replacement {
            *field = if field.is_number() {
                Value::from(
                    id.parse::<u32>()
                        .map_err(|_| Error::Invalid("invalid E2B process ID".into()))?,
                )
            } else {
                Value::from(id)
            };
        }
        Ok((Some(original), serde_json::to_vec(&msg)?))
    }
}
