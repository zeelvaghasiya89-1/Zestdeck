//! JNI owns each detached descriptor exactly once. The Java reader blocks on events,
//! never on payload bytes. Registry IDs are opaque, not native pointers.
use super::*;
use jni::{
    objects::{JClass, JIntArray, JString},
    sys::{jboolean, jlong, jstring},
    JNIEnv,
};
use serde_json::Value;
use session::Session;
use std::{
    collections::HashMap,
    ptr::null_mut,
    sync::{
        atomic::{AtomicI64, Ordering},
        Arc, Mutex, OnceLock,
    },
};
type Sessions = Mutex<HashMap<i64, Arc<Mutex<Session>>>>;
fn registry() -> &'static Sessions {
    static S: OnceLock<Sessions> = OnceLock::new();
    S.get_or_init(Default::default)
}
fn get(id: i64) -> Option<Arc<Mutex<Session>>> {
    registry().lock().ok()?.get(&id).cloned()
}
fn string(env: &mut JNIEnv, s: JString) -> Option<String> {
    Some(env.get_string(&s).ok()?.into())
}
#[no_mangle]
pub extern "system" fn Java_org_zestdeck_app_Nearby_nativeStart(
    mut env: JNIEnv,
    _: JClass,
    name: JString,
    path: JString,
) -> jlong {
    static NEXT: AtomicI64 = AtomicI64::new(1);
    let Some((name, path)) = string(&mut env, name).zip(string(&mut env, path)) else {
        return 0;
    };
    let Ok(s) = Session::with_profiles(
        name,
        path.clone().into(),
        Path::new(&path).parent().map(Path::to_path_buf),
    ) else {
        return 0;
    };
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    if let Ok(mut g) = registry().lock() {
        g.insert(id, Arc::new(Mutex::new(s)));
        return id;
    }
    0
}
#[no_mangle]
pub extern "system" fn Java_org_zestdeck_app_Nearby_nativeNext(
    env: JNIEnv,
    _: JClass,
    id: jlong,
) -> jstring {
    let Some(s) = get(id) else { return null_mut() };
    let Ok(s) = s.lock() else { return null_mut() };
    let msg = match s.events.recv_timeout(Duration::from_millis(40)) {
        Ok(v) => v.to_string(),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => String::new(),
        Err(_) => return null_mut(),
    };
    env.new_string(msg).map_or(null_mut(), |s| s.into_raw())
}
#[no_mangle]
pub extern "system" fn Java_org_zestdeck_app_Nearby_nativeCommand(
    mut env: JNIEnv,
    _: JClass,
    id: jlong,
    json: JString,
    fds: JIntArray,
) -> jboolean {
    let Ok(n) = env.get_array_length(&fds) else {
        return 0;
    };
    let mut raw = vec![0; n as usize];
    if env.get_int_array_region(&fds, 0, &mut raw).is_err() {
        return 0;
    }
    // SAFETY: private Java method is called only with fresh detachFd results.
    let files: Vec<_> = raw
        .into_iter()
        .map(|fd| unsafe { io_positional::detached(fd) })
        .collect();
    let Some(s) = get(id) else { return 1 };
    let Ok(s) = s.lock() else { return 1 };
    let Some(v) = string(&mut env, json).and_then(|j| serde_json::from_str::<Value>(&j).ok())
    else {
        return 1;
    };
    if v["op"] == "cancel" {
        s.cancel.stop();
        return 1;
    }
    if !files.is_empty() {
        let slot = if v["op"] == "send" {
            &s.inputs
        } else {
            &s.outputs
        };
        if let Ok(mut f) = slot.lock() {
            *f = files;
        } else {
            return 1;
        }
    }
    let _ = s.commands.send(v);
    1
}
#[no_mangle]
pub extern "system" fn Java_org_zestdeck_app_Nearby_nativeClose(_: JNIEnv, _: JClass, id: jlong) {
    if let Ok(mut g) = registry().lock() {
        if let Some(s) = g.remove(&id) {
            if let Ok(s) = s.lock() {
                s.cancel.close();
            }
        }
    }
}
#[no_mangle]
pub extern "system" fn Java_org_zestdeck_app_Nearby_nativeQr(
    mut env: JNIEnv,
    _: JClass,
    text: JString,
) -> jstring {
    let Some(s) = string(&mut env, text) else {
        return null_mut();
    };
    let Ok(q) = qrcode::QrCode::new(s.as_bytes()) else {
        return null_mut();
    };
    let bits: String = q
        .to_colors()
        .iter()
        .map(|v| if *v == qrcode::Color::Dark { '1' } else { '0' })
        .collect();
    env.new_string(bits).map_or(null_mut(), |s| s.into_raw())
}
