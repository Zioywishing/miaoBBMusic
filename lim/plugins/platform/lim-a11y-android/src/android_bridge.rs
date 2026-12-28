//! Real Android JNI `AccessibilityNodeProvider` bridge wrapping `accesskit_android::Adapter`.

use accesskit_android::jni::{
    EnvUnowned,
    objects::JObject,
    sys::{jfloat, jint, jobject},
};
use accesskit_android::{Adapter, PlatformAction};
use lim_a11y::accesskit::{ActionHandler, ActivationHandler, TreeUpdate};

/// Thin stateful bridge pairing `accesskit_android::Adapter` with raw `jni_sys::JNIEnv` entry
/// points used by Android shells (`LimView.kt` / `VerreNative.kt`).
#[derive(Debug, Default)]
pub struct AndroidA11yBridge {
    adapter: Adapter,
}

impl AndroidA11yBridge {
    /// Creates an inactive [`AndroidA11yBridge`].
    #[must_use]
    pub fn new() -> Self {
        Self {
            adapter: Adapter::default(),
        }
    }

    /// Applies an incremental [`TreeUpdate`] when TalkBack / Android accessibility is active and
    /// immediately raises resulting `AccessibilityEvent`s on `host_view`.
    ///
    /// # Safety
    ///
    /// `raw_env` must be a valid current-thread `JNIEnv*` and `raw_host` must be a live local/global
    /// reference to an `android.view.View` subclass.
    pub unsafe fn update_if_active(
        &mut self,
        raw_env: *mut jni_sys::JNIEnv,
        raw_host: jni_sys::jobject,
        update_factory: impl FnOnce() -> TreeUpdate,
    ) {
        if raw_env.is_null() || raw_host.is_null() {
            return;
        }
        let Some(events) = self.adapter.update_if_active(update_factory) else {
            return;
        };
        // SAFETY: Caller guarantees valid `raw_env` and `raw_host` on current JNI thread.
        let mut unowned = unsafe { EnvUnowned::from_raw(raw_env as *mut _) };
        unowned
            .with_env(|env| {
                let host = unsafe { JObject::from_raw(env, raw_host as jobject) };
                events.raise(env, &host)
            })
            .resolve::<accesskit_android::jni::errors::LogErrorAndDefault>();
    }

    /// Implements `AccessibilityNodeProvider.createAccessibilityNodeInfo(virtualViewId)`.
    ///
    /// # Safety
    ///
    /// `raw_env` and `raw_host` must be valid JNI handles on the calling Android UI thread.
    pub unsafe fn create_accessibility_node_info<H: ActivationHandler + ?Sized>(
        &mut self,
        raw_env: *mut jni_sys::JNIEnv,
        raw_host: jni_sys::jobject,
        virtual_view_id: jint,
        activation_handler: &mut H,
    ) -> jni_sys::jobject {
        if raw_env.is_null() || raw_host.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: Caller guarantees valid `raw_env` and `raw_host`.
        let mut unowned = unsafe { EnvUnowned::from_raw(raw_env as *mut _) };
        unowned
            .with_env(|env| {
                let host = unsafe { JObject::from_raw(env, raw_host as jobject) };
                let node_info = self.adapter.create_accessibility_node_info(
                    activation_handler,
                    env,
                    &host,
                    virtual_view_id,
                );
                node_info.map(|obj| obj.into_raw() as jni_sys::jobject)
            })
            .resolve::<accesskit_android::jni::errors::LogErrorAndDefault>()
    }

    /// Implements `AccessibilityNodeProvider.findFocus(focusType)`.
    ///
    /// # Safety
    ///
    /// `raw_env` and `raw_host` must be valid JNI handles on the calling Android UI thread.
    pub unsafe fn find_focus<H: ActivationHandler + ?Sized>(
        &mut self,
        raw_env: *mut jni_sys::JNIEnv,
        raw_host: jni_sys::jobject,
        focus_type: jint,
        activation_handler: &mut H,
    ) -> jni_sys::jobject {
        if raw_env.is_null() || raw_host.is_null() {
            return std::ptr::null_mut();
        }
        // SAFETY: Caller guarantees valid `raw_env` and `raw_host`.
        let mut unowned = unsafe { EnvUnowned::from_raw(raw_env as *mut _) };
        unowned
            .with_env(|env| {
                let host = unsafe { JObject::from_raw(env, raw_host as jobject) };
                let node_info = self
                    .adapter
                    .find_focus(activation_handler, env, &host, focus_type);
                node_info.map(|obj| obj.into_raw() as jni_sys::jobject)
            })
            .resolve::<accesskit_android::jni::errors::LogErrorAndDefault>()
    }

    /// Implements `AccessibilityNodeProvider.performAction(virtualViewId, action, arguments)`.
    ///
    /// # Safety
    ///
    /// `raw_env`, `raw_host`, and optional `raw_arguments` (`android.os.Bundle` or null) must be
    /// valid JNI handles on the calling Android UI thread.
    pub unsafe fn perform_action<H: ActionHandler + ?Sized>(
        &mut self,
        raw_env: *mut jni_sys::JNIEnv,
        raw_host: jni_sys::jobject,
        virtual_view_id: jint,
        action: jint,
        raw_arguments: jni_sys::jobject,
        action_handler: &mut H,
    ) -> bool {
        if raw_env.is_null() || raw_host.is_null() {
            return false;
        }
        // SAFETY: Caller guarantees valid JNI pointers.
        let mut unowned = unsafe { EnvUnowned::from_raw(raw_env as *mut _) };
        unowned
            .with_env(|env| {
                let host = unsafe { JObject::from_raw(env, raw_host as jobject) };
                let args = unsafe { JObject::from_raw(env, raw_arguments as jobject) };
                let parsed = PlatformAction::from_java(env, action, &args);
                let handled = match parsed? {
                    Some(platform_action) => {
                        if let Some(events) = self.adapter.perform_action(
                            action_handler,
                            virtual_view_id,
                            &platform_action,
                        ) {
                            events.raise(env, &host)?;
                            true
                        } else {
                            false
                        }
                    }
                    None => false,
                };
                Ok::<bool, accesskit_android::jni::errors::Error>(handled)
            })
            .resolve::<accesskit_android::jni::errors::LogErrorAndDefault>()
    }

    /// Implements `View.dispatchHoverEvent(event)` routing for TalkBack touch exploration.
    ///
    /// # Safety
    ///
    /// `raw_env` and `raw_host` must be valid JNI handles on the calling Android UI thread.
    pub unsafe fn on_hover_event<H: ActivationHandler + ?Sized>(
        &mut self,
        raw_env: *mut jni_sys::JNIEnv,
        raw_host: jni_sys::jobject,
        action: jint,
        x: jfloat,
        y: jfloat,
        activation_handler: &mut H,
    ) -> bool {
        if raw_env.is_null() || raw_host.is_null() {
            return false;
        }
        let Some(events) = self
            .adapter
            .on_hover_event(activation_handler, action, x, y)
        else {
            return false;
        };
        // SAFETY: Caller guarantees valid JNI pointers.
        let mut unowned = unsafe { EnvUnowned::from_raw(raw_env as *mut _) };
        unowned
            .with_env(|env| {
                let host = unsafe { JObject::from_raw(env, raw_host as jobject) };
                events.raise(env, &host).map(|()| true)
            })
            .resolve::<accesskit_android::jni::errors::LogErrorAndDefault>()
    }
}
