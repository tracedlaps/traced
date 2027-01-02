//! Calls into the Kotlin plugins.

use std::sync::OnceLock;

use jni::{
    JNIEnv, JavaVM,
    errors::Error,
    objects::{GlobalRef, JObject, JString, JValueOwned},
};
use serde::de::DeserializeOwned;
use tracing::warn;

use super::wire::{Failure, decode};

static PLUGINS: OnceLock<(JavaVM, [GlobalRef; 4])> = OnceLock::new();

/// In the order `register` takes them.
#[derive(Clone, Copy)]
pub enum Plugin {
    Gps,
    Imu,
    Background,
    Storage,
}

pub enum Arg<'a> {
    Str(&'a str),
    Int(i32),
    Bool(bool),
}

/// `MainActivity` hands its plugins over before Rune starts. Finding them from here would take the activity's
/// class loader: on Rust's threads, `FindClass` only sees the system's.
#[unsafe(no_mangle)]
extern "system" fn Java_com_tracedlaps_app_MainActivity_register(
    env: JNIEnv,
    _activity: JObject,
    gps: JObject,
    imu: JObject,
    background: JObject,
    storage: JObject,
) {
    // Rune sends stdout to logcat.
    let _ = tracing_subscriber::fmt().with_ansi(false).without_time().try_init();
    let plugins = [gps, imu, background, storage].map(|p| env.new_global_ref(p).expect("global ref"));
    let _ = PLUGINS.set((env.get_java_vm().expect("Java VM"), plugins));
}

impl Plugin {
    /// Calls `method`, from any thread, and decodes its reply.
    pub fn call<T: DeserializeOwned>(self, method: &str, args: &[Arg]) -> Result<T, Failure> {
        decode(self.reply(method, args))
    }

    fn reply(self, method: &str, args: &[Arg]) -> Result<String, String> {
        let (vm, plugins) = PLUGINS.get().ok_or("no plugins yet")?;
        // Attached for the thread's life, as the drains call ten times a second; so the frame frees each call's references.
        let mut env = vm.attach_current_thread_as_daemon().map_err(|e| e.to_string())?;
        let reply = env.with_local_frame(8, |env| {
            let mut signature = String::from("(");
            let mut values: Vec<JValueOwned> = Vec::new();
            for arg in args {
                let (ty, value) = match arg {
                    Arg::Str(s) => ("Ljava/lang/String;", JObject::from(env.new_string(s)?).into()),
                    Arg::Int(n) => ("I", (*n).into()),
                    Arg::Bool(b) => ("Z", (*b).into()),
                };
                signature += ty;
                values.push(value);
            }
            signature += ")Ljava/lang/String;";
            let values: Vec<_> = values.iter().map(JValueOwned::borrow).collect();
            let reply = JString::from(env.call_method(&plugins[self as usize], method, signature, &values)?.l()?);
            Ok::<String, Error>(env.get_string(&reply)?.into())
        });
        // A pending Java exception would abort the next JNI call.
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
        }
        reply.map_err(|e| {
            warn!("{method}: {e}");
            e.to_string()
        })
    }
}
