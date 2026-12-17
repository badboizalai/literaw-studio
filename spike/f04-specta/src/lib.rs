use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::ipc::Channel;
use tauri_specta::{Builder, Event, collect_commands, collect_events};

#[derive(Serialize, Deserialize, Type, Debug)]
pub struct IpcError {
    pub code: String,
}

#[derive(Serialize, Deserialize, Type, Clone, Debug, Event)]
#[tauri_specta(event_name = "dev://x")]
pub struct DevX {
    pub n: u32,
}

#[derive(Serialize, Type, Clone)]
pub struct Progress {
    pub pct: u32,
}

pub mod cmds {
    use super::*;
#[tauri::command]
pub fn ping(n: u32) -> u32 {
    n + 1
}

#[tauri::command]
pub async fn stream(on: Channel<Progress>) -> Result<(), IpcError> {
    on.send(Progress { pct: 100 }).map_err(|_| IpcError { code: "E_SEND".into() })
}

#[tauri::command]
pub async fn boom() -> Result<u32, IpcError> {
    // catch_unwind wrapper (futures) around the async body
    use futures::FutureExt;
    std::panic::AssertUnwindSafe(async { panic!("kaboom") })
        .catch_unwind()
        .await
        .map_err(|_| IpcError { code: "E_UNKNOWN".into() })
}

#[tauri::command]
pub async fn boom_unwrapped() -> Result<u32, IpcError> {
    panic!("unguarded")
}

#[cfg(feature = "u64")]
#[tauri::command]
pub fn big(x: u64) -> u64 {
    x
}


    #[cfg(feature = "raw")]
    #[tauri::command]
    pub fn raw(on: Channel<Bin>) {
        let _ = on.send(Bin(vec![1, 2, 3]));
    }
}
use cmds::*;

pub fn builder() -> Builder<tauri::test::MockRuntime> {
    let b = Builder::<tauri::test::MockRuntime>::new();
    #[cfg(feature = "u64")]
    let b = b.commands(collect_commands![big]);
    #[cfg(feature = "raw")]
    let b = b.commands(collect_commands![raw]);
    #[cfg(not(any(feature = "u64", feature = "raw")))]
    let b = b
        .commands(collect_commands![ping, stream, boom, boom_unwrapped]);
    b.events(collect_events![DevX])
}

/// Workaround: foreign `InvokeResponseBody` has no `specta::Type`; a newtype that is
/// IpcResponse (raw bytes on the wire) and typed as `ArrayBuffer`-ish via `Any`.
#[derive(Type)]
#[specta(transparent)]
pub struct Bin(#[specta(type = specta_typescript::Any)] pub Vec<u8>);
impl tauri::ipc::IpcResponse for Bin {
    fn body(self) -> tauri::Result<tauri::ipc::InvokeResponseBody> {
        Ok(tauri::ipc::InvokeResponseBody::Raw(self.0))
    }
}
