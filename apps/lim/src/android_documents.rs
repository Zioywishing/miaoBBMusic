//! The Android document picker returns app-private paths. Content URIs and
//! their temporary permissions stay in Java, including during background I/O.
use super::{ACTIVITY, entry, with_app};
use jni::{
    JNIEnv,
    errors::Result as JniResult,
    objects::{JClass, JObject, JString, JValue},
    sys::{jboolean, jlong},
};
use std::path::{Path, PathBuf};

pub fn open(request: i64, kind: &str) -> Result<(), String> {
    launch(request, kind, None)
}

pub fn save(request: i64, path: &Path, name: &str) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("导出文件需要应用内的完整路径".into());
    }
    launch(request, name, Some(path.to_str().ok_or("导出路径无效")?))
}

// App actions already hold a mutable App borrow. Only contact the Activity
// here. A later result from its looper can safely borrow the App again.
fn launch(request: i64, value: &str, source: Option<&str>) -> Result<(), String> {
    ACTIVITY.with_borrow(|slot| {
        let (vm, activity) = slot.as_ref().ok_or("Android 界面未就绪")?;
        let mut env = vm.get_env().map_err(|e| e.to_string())?;
        let result: JniResult<Option<String>> = env.with_local_frame(8, |env| {
            let picker = env
                .get_field(
                    activity.as_obj(),
                    "documents",
                    "Lcom/miaobili/lim/LimDocuments;",
                )?
                .l()?;
            let value = env.new_string(value)?;
            let id = JValue::Long(request);
            let response = if let Some(path) = source {
                let path = env.new_string(path)?;
                env.call_method(
                    &picker,
                    "save",
                    "(JLjava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                    &[id, JValue::Object(&path), JValue::Object(&value)],
                )?
            } else {
                env.call_method(
                    &picker,
                    "open",
                    "(JLjava/lang/String;)Ljava/lang/String;",
                    &[id, JValue::Object(&value)],
                )?
            };
            let reason = JString::from(response.l()?);
            if reason.is_null() {
                Ok(None)
            } else {
                Ok(Some(String::from(env.get_string(&reason)?)))
            }
        });
        match result {
            Ok(None) => Ok(()),
            Ok(Some(reason)) => Err(reason),
            Err(_) => {
                if env.exception_check().unwrap_or(false) {
                    let _ = env.exception_clear();
                }
                Err("无法启动系统文件选择器".into())
            }
        }
    })
}

/// A false return leaves ownership of a late import with the Java worker.
#[unsafe(no_mangle)]
pub extern "system" fn Java_com_miaobili_lim_LimDocuments_nativeResult(
    env: JNIEnv,
    _: JClass,
    owner: JObject,
    request: jlong,
    path: JString,
    error: JString,
) -> jboolean {
    entry(env, |env| {
        let current = ACTIVITY.with_borrow(|slot| match slot {
            Some((_, activity)) => env.is_same_object(activity.as_obj(), &owner),
            None => Ok(false),
        })?;
        if !current {
            return Ok(0);
        }
        let result = if !error.is_null() {
            Err(String::from(env.get_string(&error)?))
        } else if path.is_null() {
            Ok(None)
        } else {
            Ok(Some(PathBuf::from(String::from(env.get_string(&path)?))))
        };
        with_app(|app| {
            app.document_result(request, result);
            Ok(1)
        })
    })
}
