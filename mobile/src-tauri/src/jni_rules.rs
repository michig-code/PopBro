//! JNI entry points for app.popbro.tabs.Rules (Kotlin). Called on WebView
//! worker threads for every subresource / navigation, so they must be fast
//! and must never panic across the FFI boundary.

use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jstring, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;

fn get(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(|s| s.into()).unwrap_or_default()
}

fn ret(env: &mut JNIEnv, s: String) -> jstring {
    env.new_string(s).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_app_popbro_tabs_Rules_blockRequest<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    url: JString<'l>,
    page: JString<'l>,
) -> jboolean {
    let (u, p) = (get(&mut env, &url), get(&mut env, &page));
    match std::panic::catch_unwind(|| crate::guard::block_request(&u, &p)) {
        Ok(true) => JNI_TRUE,
        _ => JNI_FALSE,
    }
}

#[no_mangle]
pub extern "system" fn Java_app_popbro_tabs_Rules_checkUrl<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    url: JString<'l>,
) -> jstring {
    let u = get(&mut env, &url);
    let out = std::panic::catch_unwind(|| crate::guard::check_url(&u).to_string()).unwrap_or_else(|_| "{}".into());
    ret(&mut env, out)
}

#[no_mangle]
pub extern "system" fn Java_app_popbro_tabs_Rules_scanScript<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    src: JString<'l>,
    script_url: JString<'l>,
    page: JString<'l>,
) -> jstring {
    let (s, u, p) = (get(&mut env, &src), get(&mut env, &script_url), get(&mut env, &page));
    let out = std::panic::catch_unwind(|| crate::guard::scan_script(&s, &u, &p).to_string()).unwrap_or_else(|_| "{}".into());
    ret(&mut env, out)
}
