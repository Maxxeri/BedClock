//! Installed-app list and launching through Android's PackageManager (JNI).
use jni::{objects::{JIntArray, JObject, JString, JValue}, JNIEnv, JavaVM};
use std::sync::OnceLock;

/// (JavaVM, Activity) pointers, set once in `android_main`.
pub static HANDLES: OnceLock<(usize, usize)> = OnceLock::new();
const PX: i32 = 96;

pub struct AppEntry { pub label: String, pub pkg: String, pub class: String, pub icon: Vec<u8> }

fn with_env<T>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>) -> Option<T> {
    let &(vm, act) = HANDLES.get()?;
    let vm = unsafe { JavaVM::from_raw(vm as *mut _) }.ok()?;
    let mut env = vm.attach_current_thread().ok()?;
    let act = unsafe { JObject::from_raw(act as *mut _) };
    let out = f(&mut env, &act);
    if out.is_err() { let _ = env.exception_clear(); }
    out.ok()
}

fn text(env: &mut JNIEnv, o: JObject) -> jni::errors::Result<String> {
    let s = JString::from(o);
    let v: String = env.get_string(&s)?.into();
    Ok(v)
}

fn main_intent<'a>(env: &mut JNIEnv<'a>) -> jni::errors::Result<JObject<'a>> {
    let action = env.new_string("android.intent.action.MAIN")?;
    let intent = env.new_object("android/content/Intent", "(Ljava/lang/String;)V", &[JValue::Object(&action)])?;
    let cat = env.new_string("android.intent.category.LAUNCHER")?;
    env.call_method(&intent, "addCategory", "(Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&cat)])?;
    Ok(intent)
}

fn icon(env: &mut JNIEnv, info: &JObject, pm: &JObject) -> jni::errors::Result<Vec<u8>> {
    let d = env.call_method(info, "loadIcon", "(Landroid/content/pm/PackageManager;)Landroid/graphics/drawable/Drawable;", &[JValue::Object(pm)])?.l()?;
    let cfg = env.get_static_field("android/graphics/Bitmap$Config", "ARGB_8888", "Landroid/graphics/Bitmap$Config;")?.l()?;
    let bmp = env.call_static_method("android/graphics/Bitmap", "createBitmap", "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;", &[JValue::Int(PX), JValue::Int(PX), JValue::Object(&cfg)])?.l()?;
    let canvas = env.new_object("android/graphics/Canvas", "(Landroid/graphics/Bitmap;)V", &[JValue::Object(&bmp)])?;
    env.call_method(&d, "setBounds", "(IIII)V", &[JValue::Int(0), JValue::Int(0), JValue::Int(PX), JValue::Int(PX)])?;
    env.call_method(&d, "draw", "(Landroid/graphics/Canvas;)V", &[JValue::Object(&canvas)])?;
    let arr: JIntArray = env.new_int_array(PX * PX)?;
    env.call_method(&bmp, "getPixels", "([IIIIIII)V", &[JValue::Object(&arr), JValue::Int(0), JValue::Int(PX), JValue::Int(0), JValue::Int(0), JValue::Int(PX), JValue::Int(PX)])?;
    let mut argb = vec![0i32; (PX * PX) as usize];
    env.get_int_array_region(&arr, 0, &mut argb)?;
    Ok(argb.iter().flat_map(|&c| { let [a, r, g, b] = (c as u32).to_be_bytes(); [r, g, b, a] }).collect())
}

pub fn list() -> Vec<AppEntry> {
    let mut v = with_env(|env, act| {
        let pm = env.call_method(act, "getPackageManager", "()Landroid/content/pm/PackageManager;", &[])?.l()?;
        let intent = main_intent(env)?;
        let found = env.call_method(&pm, "queryIntentActivities", "(Landroid/content/Intent;I)Ljava/util/List;", &[JValue::Object(&intent), JValue::Int(0)])?.l()?;
        let n = env.call_method(&found, "size", "()I", &[])?.i()?;
        let mut out = Vec::new();
        for i in 0..n {
            let one: jni::errors::Result<AppEntry> = env.with_local_frame(32, |env| {
                let info = env.call_method(&found, "get", "(I)Ljava/lang/Object;", &[JValue::Int(i)])?.l()?;
                let seq = env.call_method(&info, "loadLabel", "(Landroid/content/pm/PackageManager;)Ljava/lang/CharSequence;", &[JValue::Object(&pm)])?.l()?;
                let s = env.call_method(&seq, "toString", "()Ljava/lang/String;", &[])?.l()?;
                let label = text(env, s)?;
                let ai = env.get_field(&info, "activityInfo", "Landroid/content/pm/ActivityInfo;")?.l()?;
                let p = env.get_field(&ai, "packageName", "Ljava/lang/String;")?.l()?;
                let pkg = text(env, p)?;
                let c = env.get_field(&ai, "name", "Ljava/lang/String;")?.l()?;
                let class = text(env, c)?;
                let icon = icon(env, &info, &pm).unwrap_or_default();
                let _ = env.exception_clear();
                Ok(AppEntry { label, pkg, class, icon })
            });
            match one { Ok(a) => out.push(a), Err(_) => { let _ = env.exception_clear(); } }
        }
        Ok(out)
    }).unwrap_or_default();
    v.sort_by_key(|a| a.label.to_lowercase());
    v
}

pub fn launch(pkg: &str, class: &str) {
    with_env(|env, act| {
        env.with_local_frame(16, |env| -> jni::errors::Result<()> {
            let intent = main_intent(env)?;
            let p = env.new_string(pkg)?;
            let c = env.new_string(class)?;
            env.call_method(&intent, "setClassName", "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;", &[JValue::Object(&p), JValue::Object(&c)])?;
            // FLAG_ACTIVITY_NEW_TASK
            env.call_method(&intent, "addFlags", "(I)Landroid/content/Intent;", &[JValue::Int(0x1000_0000)])?;
            env.call_method(act, "startActivity", "(Landroid/content/Intent;)V", &[JValue::Object(&intent)])?;
            Ok(())
        })
    });
}
