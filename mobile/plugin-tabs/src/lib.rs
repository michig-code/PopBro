//! Thin Rust side of the PopBro Android plugin. Everything happens in
//! Kotlin (android/src/main/java/TabsPlugin.kt); the app calls it through
//! [`Native::call`], which forwards to `run_mobile_plugin_async`.

use serde::de::DeserializeOwned;
use serde::Serialize;
use tauri::plugin::{Builder, TauriPlugin};
use tauri::{Manager, Runtime};

#[cfg(target_os = "android")]
use tauri::plugin::PluginHandle;

pub struct Native<R: Runtime> {
    #[cfg(target_os = "android")]
    handle: PluginHandle<R>,
    #[cfg(not(target_os = "android"))]
    _r: std::marker::PhantomData<fn() -> R>,
}

impl<R: Runtime> Native<R> {
    /// Run a Kotlin `@Command` and deserialize its result.
    pub async fn call<T: DeserializeOwned>(&self, cmd: &str, payload: impl Serialize) -> Result<T, String> {
        #[cfg(target_os = "android")]
        {
            self.handle.run_mobile_plugin_async(cmd, payload).await.map_err(|e| e.to_string())
        }
        #[cfg(not(target_os = "android"))]
        {
            let _ = payload;
            Err(format!("{cmd}: only available on Android"))
        }
    }
}

pub trait NativeExt<R: Runtime> {
    fn native(&self) -> &Native<R>;
}

impl<R: Runtime, T: Manager<R>> NativeExt<R> for T {
    fn native(&self) -> &Native<R> {
        self.state::<Native<R>>().inner()
    }
}

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("popbro-tabs")
        .setup(|app, _api| {
            #[cfg(target_os = "android")]
            let native = Native { handle: _api.register_android_plugin("app.popbro.tabs", "TabsPlugin")? };
            #[cfg(not(target_os = "android"))]
            let native = Native::<R> { _r: std::marker::PhantomData };
            app.manage(native);
            Ok(())
        })
        .build()
}
