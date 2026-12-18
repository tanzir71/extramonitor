//! Machine-readable JSON-lines events on stdout for `extramonitord` (`--events json`).

use std::sync::atomic::{AtomicBool, Ordering};

static JSON_EVENTS: AtomicBool = AtomicBool::new(false);

pub fn enable_json() {
    JSON_EVENTS.store(true, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    JSON_EVENTS.load(Ordering::Relaxed)
}

pub fn emit(event: &str, data: serde_json::Value) {
    if !enabled() {
        return;
    }
    let mut obj = match data {
        serde_json::Value::Object(map) => map,
        other => {
            let mut m = serde_json::Map::new();
            m.insert("data".into(), other);
            m
        }
    };
    obj.insert("event".into(), serde_json::Value::String(event.into()));
    if let Ok(line) = serde_json::to_string(&serde_json::Value::Object(obj)) {
        println!("{line}");
    }
}

pub fn emit_error(code: &str, message: &str) {
    emit(
        "error",
        serde_json::json!({ "code": code, "message": message }),
    );
}
