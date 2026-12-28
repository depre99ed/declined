//! Pont entre Rust et Kotlin (`Natif.kt`). Trois passages, pas un de plus : une demande et sa réponse en
//! texte, des octets pour le coffre, un numéro de fichier ouvert. Rien de ce qui y passe n'est journalisé.

use std::collections::HashMap;
use std::fs::File;
use std::io;
use std::os::fd::FromRawFd;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use jni::objects::{GlobalRef, JByteArray, JClass, JObject, JString, JValue};
use jni::{JNIEnv, JavaVM};
use serde_json::{json, Value};
use tokio::sync::oneshot;

static JAVA: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();
/// Demandes dont la réponse viendra plus tard (sélecteur de fichiers, autorisation).
static WAITING: Mutex<Option<HashMap<u32, oneshot::Sender<Value>>>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<T>) -> Option<T> {
    let (vm, class) = JAVA.get()?;
    let mut env = vm.attach_current_thread_as_daemon().ok()?;
    let class: &JClass = class.as_obj().into();
    let r = env.with_local_frame(16, |env| f(env, class)).ok();
    // Une exception Kotlin laissée en place ferait tomber l'appli à l'appel suivant.
    if env.exception_check().unwrap_or(false) {
        let _ = env.exception_clear();
    }
    r
}

/// Demande à Kotlin. `None` : la demande a échoué.
pub fn ask(what: &str, arg: Value) -> Option<String> {
    with(|env, class| {
        let (w, a) = (env.new_string(what)?, env.new_string(arg.to_string())?);
        let r = env.call_static_method(class, "appeler", "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;", &[JValue::Object(&w), JValue::Object(&a)])?.l()?;
        if r.is_null() {
            return Ok(None);
        }
        let s: String = env.get_string(&JString::from(r))?.into();
        Ok(Some(s))
    })
    .flatten()
}

/// Demande dont la réponse dépend de la personne. `None` : annulée.
pub async fn ask_later(what: &str, mut arg: Value) -> Option<Value> {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let (tx, rx) = oneshot::channel();
    WAITING.lock().unwrap().get_or_insert_default().insert(id, tx);
    arg["id"] = json!(id);
    if ask(what, arg).is_none() {
        WAITING.lock().unwrap().get_or_insert_default().remove(&id);
        return None;
    }
    rx.await.ok().filter(|v| !v.is_null())
}

/// Coffre d'Android (Keystore) : `on` protège, sinon ouvre. Attend la personne si une empreinte est demandée.
pub fn vault(on: bool, fingerprint: bool, data: &[u8]) -> Option<Vec<u8>> {
    with(|env, class| {
        let b = env.byte_array_from_slice(data)?;
        let r = env.call_static_method(class, "coffre", "(ZZ[B)[B", &[on.into(), fingerprint.into(), JValue::Object(&b)])?.l()?;
        // Côté Java aussi, la clé ne traîne pas.
        let zero = vec![0i8; data.len()];
        env.set_byte_array_region(&b, 0, &zero)?;
        if r.is_null() {
            return Ok(None);
        }
        let r = JByteArray::from(r);
        let out = env.convert_byte_array(&r)?;
        env.set_byte_array_region(&r, 0, &vec![0i8; out.len()])?;
        Ok(Some(out))
    })
    .flatten()
}

/// Ouvre un document prêté par le sélecteur d'Android. Le fichier rendu est à nous : refermé avec `File`.
pub fn document(n: u32, write: bool) -> io::Result<File> {
    let fd = with(|env, class| env.call_static_method(class, "ouvrir", "(IZ)I", &[(n as i32).into(), write.into()])?.i()).unwrap_or(-1);
    if fd < 0 {
        return Err(io::Error::new(io::ErrorKind::NotFound, "Ce fichier n'est plus accessible. Choisis-le de nouveau."));
    }
    // SAFETY: Kotlin vient de détacher ce descripteur (`detachFd`), personne d'autre ne le fermera.
    Ok(unsafe { File::from_raw_fd(fd) })
}

/// Image prêtée, décodée par Android et réduite : PNG.
pub fn image(n: u32, side: u32) -> Option<Vec<u8>> {
    with(|env, class| {
        let r = env.call_static_method(class, "image", "(II)[B", &[(n as i32).into(), (side as i32).into()])?.l()?;
        if r.is_null() {
            return Ok(None);
        }
        Ok(Some(env.convert_byte_array(JByteArray::from(r))?))
    })
    .flatten()
}

/// Trame reçue d'un appel, vers la page.
pub fn media(frame: &[u8]) {
    with(|env, class| {
        let b = env.byte_array_from_slice(frame)?;
        env.call_static_method(class, "media", "([B)V", &[JValue::Object(&b)])?;
        Ok(())
    });
}

// ---------------------------------------------------------------- appelés par Kotlin

/// Au lancement du processus, avant toute fenêtre et tout service.
#[unsafe(no_mangle)]
extern "system" fn Java_app_declined_messenger_Natif_preparer(mut env: JNIEnv, class: JClass, dir: JString, libs: JString) {
    let (Ok(vm), Ok(class)) = (env.get_java_vm(), env.new_global_ref(&class)) else { return };
    let mut text = |s: &JString| env.get_string(s).map(String::from).unwrap_or_default();
    super::prepare(text(&dir).into(), text(&libs).into());
    let _ = JAVA.set((vm, class));
}

#[unsafe(no_mangle)]
extern "system" fn Java_app_declined_messenger_Natif_dire(mut env: JNIEnv, _: JClass, what: JString, arg: JString) {
    let mut text = |s: &JString| env.get_string(s).map(String::from).unwrap_or_default();
    let (what, arg) = (text(&what), serde_json::from_str::<Value>(&text(&arg)).unwrap_or(Value::Null));
    if what == "reponse" {
        let id = arg["id"].as_u64().unwrap_or_default() as u32;
        if let Some(tx) = WAITING.lock().unwrap().get_or_insert_default().remove(&id) {
            let _ = tx.send(arg["valeur"].clone());
        }
        return;
    }
    // Une panique ne doit pas traverser la frontière avec Java.
    let _ = std::panic::catch_unwind(|| super::told(&what, arg));
}

/// Trame encodée par la page, par un canal d'octets propre à Android (voir `Page.kt`).
#[unsafe(no_mangle)]
extern "system" fn Java_app_declined_messenger_Natif_trame(env: JNIEnv, _: JClass, frame: JByteArray) {
    if let Ok(b) = env.convert_byte_array(&frame) {
        let _ = std::panic::catch_unwind(|| super::frame_out(&b));
    }
}

/// Service relancé par Android sans fenêtre (appli tuée, téléphone redémarré) : le réseau a besoin du contexte
/// que Tauri ne donne qu'à l'ouverture de la fenêtre.
#[unsafe(no_mangle)]
extern "system" fn Java_app_declined_messenger_Natif_contexte(env: JNIEnv, _: JClass, context: JObject, on: jni::sys::jboolean) {
    static OURS: Mutex<Option<GlobalRef>> = Mutex::new(None);
    let mut ours = OURS.lock().unwrap();
    if on != 0 {
        if let (None, Ok(vm), Ok(c)) = (&*ours, env.get_java_vm(), env.new_global_ref(&context)) {
            // SAFETY: la référence globale est gardée dans OURS ; Kotlin n'appelle ceci qu'avant toute fenêtre.
            unsafe { ndk_context::initialize_android_context(vm.get_java_vm_pointer().cast(), c.as_obj().as_raw().cast()) };
            *ours = Some(c);
        }
    } else if let Some(c) = ours.take() {
        // SAFETY: posé ci-dessus. Tauri pose le sien juste après, sur ce même fil. La référence reste valide :
        // un autre fil peut encore être en train de la lire.
        unsafe { ndk_context::release_android_context() };
        std::mem::forget(c);
    }
}
