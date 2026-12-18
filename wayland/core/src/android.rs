//! JNI entry points for com.termux.pave.Native. All work happens on the compositor thread; these only queue `Input`s.

use crate::{Input, State};
use jni::objects::{GlobalRef, JClass, JObject, JString, JValue};
use jni::sys::{jboolean, jfloat, jint, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

static SENDER: Mutex<Option<crate::Sender<Input>>> = Mutex::new(None);
static FAULT_PENDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static START: OnceLock<Instant> = OnceLock::new();

fn now() -> u32 {
    START.get_or_init(Instant::now).elapsed().as_millis() as u32
}

fn send(ev: Input) {
    if let Some(tx) = SENDER.lock().unwrap().as_ref() {
        let _ = tx.send(ev);
    }
}

/// Android MotionEvent button state bits to evdev button codes.
fn evdev_button(android: i32) -> u32 {
    match android {
        2 => 0x111, // BUTTON_SECONDARY -> BTN_RIGHT
        4 => 0x112, // BUTTON_TERTIARY -> BTN_MIDDLE
        8 => 0x113, // BUTTON_BACK -> BTN_SIDE
        16 => 0x114, // BUTTON_FORWARD -> BTN_EXTRA
        _ => 0x110, // BUTTON_PRIMARY -> BTN_LEFT
    }
}

/// Starts the compositor thread serving the socket at `path`. Returns false if it cannot start.
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_start(mut env: JNIEnv, _: JClass, path: JString, width: jint, height: jint, scale: jint) -> jboolean {
    android_logger::init_once(android_logger::Config::default().with_max_level(log::LevelFilter::Info).with_tag("twl"));
    forward_stderr();
    let Ok(path) = env.get_string(&path).map(String::from) else { return JNI_FALSE };
    let mut slot = SENDER.lock().unwrap();
    if slot.is_some() {
        return JNI_TRUE; // already running (activity recreated)
    }
    let path = std::path::PathBuf::from(path);
    let _ = std::fs::remove_file(&path);
    let clipboard_out = clipboard_data_callback(&mut env);
    let ime_out = ime_callback(&mut env);
    let capture_out = capture_callback(&mut env);
    let scale_out = scale_callback(&mut env);
    let (idle_inhibit_out, bell_out) = display_callbacks(&mut env);
    // `quit` on the control socket: the service stops itself (and the compositor with it), as its notification's Stop button does. Android may
    // freeze the process as soon as the service is gone, before the compositor thread has dropped its socket: so wait for it here, and
    // remove what it leaves (the socket and its lock file) ourselves, so the next start finds nothing stale.
    let quit_path = path.clone();
    crate::ctl::set_quit_hook(Bridge::new(&mut env, "com/termux/pave/CompositorService").map(|b| {
        std::sync::Arc::new(move || {
            let r = b.with(|env, class| env.call_static_method(class, "quit", "()V", &[]).map(|_| ()));
            for _ in 0..80 {
                if SENDER.lock().unwrap().is_none() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            // unless a new start already took the name
            if SENDER.lock().unwrap().is_none() {
                let _ = std::fs::remove_file(&quit_path);
                let mut lock = quit_path.clone().into_os_string();
                lock.push(".lock");
                let _ = std::fs::remove_file(lock);
            }
            r
        }) as std::sync::Arc<dyn Fn() + Send + Sync>
    }));
    let (tx, rx) = crate::channel();
    // the X11 window manager of the rootless Xwayland (started by the user from Termux: pave x11) attaches when its socket appears
    crate::xconn::supervise(path.parent().unwrap_or(std::path::Path::new(".")).join(".X11-unix/X8"), tx.clone());
    crate::ctl::serve(path.with_file_name("termux-wayland.ctl"), tx.clone());
    *slot = Some(tx);
    std::thread::Builder::new()
        .name("twl-compositor".into())
        .spawn(move || {
            let display = match wayland_server::Display::<State>::new() {
                Ok(d) => d,
                Err(e) => return log::error!("display: {e}"),
            };
            let mut state = State::new(&display.handle(), (width, height));
            state.output_scale120 = scale.clamp(120, 480);
            state.clipboard_data_out = clipboard_out;
            state.ime_out = ime_out;
            state.capture_out = capture_out;
            state.scale_out = scale_out;
            state.idle_inhibit_out = idle_inhibit_out;
            state.bell_out = bell_out;
            log::info!("serving {}", path.display());
            if let Err(e) = crate::run(&path, state, display, rx) {
                log::error!("compositor stopped: {e}");
            }
            *SENDER.lock().unwrap() = None;
        })
        .map(|_| JNI_TRUE)
        .unwrap_or(JNI_FALSE)
}

#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_stop(_: JNIEnv, _: JClass) {
    send(Input::Quit);
}

/// A window manager command ("window:next", "workspace:2" ...).
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_wm(mut env: JNIEnv, _: JClass, cmd: JString) {
    if let Ok(c) = env.get_string(&cmd).map(String::from) {
        send(Input::Wm(c));
    }
}

/// The keyboard layout (an id like "de", see `keymap::LAYOUTS`).
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_setLayout(mut env: JNIEnv, _: JClass, id: JString) {
    if let Ok(id) = env.get_string(&id).map(String::from) {
        send(Input::Layout(id));
    }
}

/// A mouse or trackpad is in use (the pointer image is drawn) or only touch (it is not).
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_showCursor(_: JNIEnv, _: JClass, on: jboolean) {
    send(Input::ShowCursor(on != 0));
}

/// How many Wayland clients are connected.
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_clientCount(_: JNIEnv, _: JClass) -> jint {
    crate::state::CLIENTS.load(std::sync::atomic::Ordering::Relaxed)
}

/// The display's refresh rate in millihertz.
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_refreshRate(_: JNIEnv, _: JClass, mhz: jint) {
    send(Input::Refresh(mhz));
}

#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_windowChanged(env: JNIEnv, _: JClass, surface: JObject, width: jint, height: jint, scale: jint) {
    let win = unsafe { ndk_sys::ANativeWindow_fromSurface(env.get_raw() as *mut _, surface.as_raw() as *mut _) };
    if !win.is_null() {
        send(Input::Window { ptr: win as usize, width, height, scale });
    }
}

/// Blocks until the swapchain is gone: Android requires that before the Surface is released.
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_windowLost(_: JNIEnv, _: JClass) {
    let (tx, rx) = std::sync::mpsc::channel();
    send(Input::WindowLost(tx));
    let _ = rx.recv_timeout(std::time::Duration::from_secs(2));
}

#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_pointerMotion(_: JNIEnv, _: JClass, x: jfloat, y: jfloat) {
    send(Input::PointerMotion { time: now(), x: x as f64, y: y as f64 });
}

#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_pointerButton(_: JNIEnv, _: JClass, button: jint, pressed: jboolean) {
    send(Input::PointerButton { time: now(), button: evdev_button(button), pressed: pressed != 0 });
}

#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_pointerAxis(_: JNIEnv, _: JClass, dx: jfloat, dy: jfloat) {
    send(Input::PointerAxis { time: now(), dx: dx as f64, dy: dy as f64 });
}

/// `key` is an Android key code; unmapped keys are dropped.
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_key(_: JNIEnv, _: JClass, key: jint, pressed: jboolean) {
    let code = crate::keymap::android_to_evdev(key);
    if code != 0 {
        send(Input::Key { time: now(), key: code, pressed: pressed != 0 });
    }
}

/// A trackpad gesture. kind: 0 swipe, 1 pinch, 2 hold; phase: 0 begin (`a` = fingers), 1 update (a, b = dx, dy in pixels; c = scale; d = rotation),
/// 2 end, 3 cancelled.
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_gesture(_: JNIEnv, _: JClass, kind: jint, phase: jint, a: jfloat, b: jfloat, c: jfloat, d: jfloat) {
    use crate::gestures::{GestureKind, GesturePhase};
    let kind = match kind {
        0 => GestureKind::Swipe,
        1 => GestureKind::Pinch,
        _ => GestureKind::Hold,
    };
    let phase = match phase {
        0 => GesturePhase::Begin { fingers: a as u32 },
        1 => GesturePhase::Update { dx: a as f64, dy: b as f64, scale: c as f64, rotation: d as f64 },
        2 => GesturePhase::End { cancelled: false },
        _ => GesturePhase::End { cancelled: true },
    };
    send(Input::Gesture { time: now(), kind, phase });
}

/// The stylus. phase: 0 hover, 1 down, 2 move, 3 up, 4 out (left the screen); pressure 0..1; tilt in degrees; buttons: bit 0 first barrel button, bit 1 second.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub extern "system" fn Java_com_termux_pave_Native_stylus(_: JNIEnv, _: JClass, eraser: jboolean, phase: jint, x: jfloat, y: jfloat, pressure: jfloat, tilt_x: jfloat, tilt_y: jfloat, buttons: jint) {
    use crate::tablet::{Phase, Stylus};
    let phase = match phase {
        0 => Phase::Hover,
        1 => Phase::Down,
        2 => Phase::Move,
        3 => Phase::Up,
        _ => Phase::Out,
    };
    send(Input::Stylus {
        time: now(),
        stylus: Stylus { eraser: eraser != 0, phase, x: x as f64, y: y as f64, pressure: pressure as f64, tilt_x: tilt_x as f64, tilt_y: tilt_y as f64, buttons: buttons as u32 },
    });
}

/// action: 0 down, 1 move, 2 up
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_touch(_: JNIEnv, _: JClass, action: jint, id: jint, x: jfloat, y: jfloat) {
    let (time, x, y) = (now(), x as f64, y as f64);
    send(match action {
        0 => Input::TouchDown { time, id, x, y },
        1 => Input::TouchMotion { time, id, x, y },
        _ => Input::TouchUp { time, id },
    });
}

/// Sends everything the process writes to stderr to logcat (apps have no stderr otherwise).
fn forward_stderr() {
    use std::io::BufRead;
    use std::os::fd::FromRawFd;
    let mut fds = [0i32; 2];
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return;
    }
    unsafe { libc::dup2(fds[1], 2) };
    let reader = unsafe { std::fs::File::from_raw_fd(fds[0]) };
    std::thread::spawn(move || {
        for line in std::io::BufReader::new(reader).lines().map_while(Result::ok) {
            log::info!(target: "twl-stderr", "{line}");
            // libmali prints this from its own thread; MediaTek's driver hides VK_ERROR_DEVICE_LOST, so it is the only sign
            if line.contains("GROUP_ERROR_FATAL") && !FAULT_PENDING.swap(true, std::sync::atomic::Ordering::SeqCst) {
                std::thread::spawn(|| {
                    // one fault reports several lines; let the driver settle, then rebuild once
                    std::thread::sleep(std::time::Duration::from_millis(500));
                    FAULT_PENDING.store(false, std::sync::atomic::Ordering::SeqCst);
                    send(Input::GpuFault);
                });
            }
        }
    });
}

/// A Kotlin object whose static methods the compositor thread calls. The class is looked up here, on a Java thread: a thread started
/// from native code cannot find application classes by name.
#[derive(Clone)]
struct Bridge {
    vm: std::sync::Arc<jni::JavaVM>,
    class: std::sync::Arc<GlobalRef>,
}

impl Bridge {
    fn new(env: &mut JNIEnv, class: &str) -> Option<Bridge> {
        let vm = std::sync::Arc::new(env.get_java_vm().ok()?);
        let class = env.find_class(class).ok().and_then(|c| env.new_global_ref(c).ok())?;
        Some(Bridge { vm, class: std::sync::Arc::new(class) })
    }

    /// Runs `f` on the compositor thread attached to the JVM; a Java exception is cleared (it must never reach the event loop).
    fn with(&self, f: impl FnOnce(&mut JNIEnv, &JClass) -> jni::errors::Result<()>) {
        let Ok(mut env) = self.vm.attach_current_thread() else { return };
        let class = unsafe { JClass::from_raw(self.class.as_raw()) };
        if f(&mut env, &class).is_err() {
            let _ = env.exception_clear();
        }
    }

    /// `static void method(boolean)`.
    fn flag(&self, method: &'static str, on: bool) {
        self.with(|env, class| env.call_static_method(class, method, "(Z)V", &[JValue::Bool(on as u8)]).map(|_| ()));
    }
}

/// A client changed the output scale (wlr-randr): `Compositor.saveScale(int)` remembers it (120ths).
fn scale_callback(env: &mut JNIEnv) -> Option<std::sync::Arc<dyn Fn(i32) + Send + Sync>> {
    let bridge = Bridge::new(env, "com/termux/pave/Compositor")?;
    Some(std::sync::Arc::new(move |s: i32| {
        bridge.with(|env, class| env.call_static_method(class, "saveScale", "(I)V", &[JValue::Int(s)]).map(|_| ()));
    }))
}

/// What a Wayland client copies (text, html, png) goes to `ClipboardBridge.fromWayland(String[] mimes, byte[][] data)`.
fn clipboard_data_callback(env: &mut JNIEnv) -> Option<std::sync::Arc<dyn Fn(Vec<(String, Vec<u8>)>) + Send + Sync>> {
    let bridge = Bridge::new(env, "com/termux/pave/ClipboardBridge")?;
    Some(std::sync::Arc::new(move |items: Vec<(String, Vec<u8>)>| {
        bridge.with(|env, class| {
            let string_class = env.find_class("java/lang/String")?;
            let bytes_class = env.find_class("[B")?;
            let empty = env.new_string("")?;
            let mimes = env.new_object_array(items.len() as i32, &string_class, &empty)?;
            let nothing = env.new_byte_array(0)?;
            let data = env.new_object_array(items.len() as i32, &bytes_class, &nothing)?;
            for (i, (mime, bytes)) in items.iter().enumerate() {
                let m = env.new_string(mime)?;
                env.set_object_array_element(&mimes, i as i32, &m)?;
                let b = env.byte_array_from_slice(bytes)?;
                env.set_object_array_element(&data, i as i32, &b)?;
            }
            env.call_static_method(class, "fromWayland", "([Ljava/lang/String;[[B)V", &[JValue::Object(&mimes), JValue::Object(&data)]).map(|_| ())
        })
    }))
}

/// The Android clipboard changed (or the app got focus): these items (mime types and their bytes) become the Wayland selection.
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_clipboardDataFromAndroid(mut env: JNIEnv, _: JClass, mimes: jni::objects::JObjectArray, data: jni::objects::JObjectArray) {
    let n = env.get_array_length(&mimes).unwrap_or(0);
    let mut items = Vec::new();
    for i in 0..n {
        let (Ok(m), Ok(d)) = (env.get_object_array_element(&mimes, i), env.get_object_array_element(&data, i)) else { continue };
        let Ok(mime) = env.get_string(&jni::objects::JString::from(m)).map(String::from) else { continue };
        let Ok(bytes) = env.convert_byte_array(jni::objects::JByteArray::from(d)) else { continue };
        items.push((mime, bytes));
    }
    send(Input::ClipboardData(items));
}

/// The Android clipboard changed (or the app got focus): this text becomes the Wayland selection.
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_clipboardFromAndroid(mut env: JNIEnv, _: JClass, text: JString) {
    if let Ok(t) = env.get_string(&text).map(String::from) {
        send(Input::Clipboard(t));
    }
}

/// The active text input's state goes to `ImeBridge.onState(enabled, purpose, hint, text, cursor, anchor)`.
fn ime_callback(env: &mut JNIEnv) -> Option<std::sync::Arc<dyn Fn(crate::text_input::ImeState) + Send + Sync>> {
    let bridge = Bridge::new(env, "com/termux/pave/ImeBridge")?;
    Some(std::sync::Arc::new(move |st: crate::text_input::ImeState| {
        bridge.with(|env, class| {
            let text = env.new_string(&st.text)?;
            let args = [JValue::Bool(st.enabled as u8), JValue::Int(st.purpose as i32), JValue::Int(st.hint as i32), JValue::Object(&text), JValue::Int(st.cursor), JValue::Int(st.anchor)];
            env.call_static_method(class, "onState", "(ZIILjava/lang/String;II)V", &args).map(|_| ())
        })
    }))
}

/// A character from a key event without a physical key: typed with the keys that make it in the compositor's layout.
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_typeText(mut env: JNIEnv, _: JClass, text: JString) {
    if let Ok(t) = env.get_string(&text).map(String::from) {
        send(Input::TypeText(t));
    }
}

/// Input method text committed by Android's keyboard.
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_imeCommit(mut env: JNIEnv, _: JClass, text: JString) {
    if let Ok(t) = env.get_string(&text).map(String::from) {
        send(Input::ImeCommit(t));
    }
}

/// Text being composed (the keyboard's current word); an empty string clears the composition.
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_imeComposing(mut env: JNIEnv, _: JClass, text: JString, cursor: jint) {
    if let Ok(t) = env.get_string(&text).map(String::from) {
        send(Input::ImePreedit { text: t, cursor_begin: cursor, cursor_end: cursor });
    }
}

#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_imeDelete(_: JNIEnv, _: JClass, before: jint, after: jint) {
    send(Input::ImeDelete { before: before.max(0) as u32, after: after.max(0) as u32 });
}

#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_imeFinish(_: JNIEnv, _: JClass) {
    send(Input::ImeFinish);
}

/// A lock/confine became active or ended: `ImeBridge.onCapture(on)` (the view requests/releases pointer capture).
fn capture_callback(env: &mut JNIEnv) -> Option<std::sync::Arc<dyn Fn(bool) + Send + Sync>> {
    let bridge = Bridge::new(env, "com/termux/pave/ImeBridge")?;
    Some(std::sync::Arc::new(move |on| bridge.flag("onCapture", on)))
}

/// Display behaviour clients ask for: the screen stays on while an idle inhibitor shows content, the system bell vibrates.
fn display_callbacks(env: &mut JNIEnv) -> (Option<std::sync::Arc<dyn Fn(bool) + Send + Sync>>, Option<std::sync::Arc<dyn Fn() + Send + Sync>>) {
    let Some(bridge) = Bridge::new(env, "com/termux/pave/DisplayBridge") else { return (None, None) };
    let b = bridge.clone();
    let idle: std::sync::Arc<dyn Fn(bool) + Send + Sync> = std::sync::Arc::new(move |on| b.flag("onIdleInhibit", on));
    let bell: std::sync::Arc<dyn Fn() + Send + Sync> = std::sync::Arc::new(move || bridge.with(|env, class| env.call_static_method(class, "onBell", "()V", &[]).map(|_| ())));
    (Some(idle), Some(bell))
}

/// Motion of the captured pointer in pixels (`MotionEvent.getX/getY` of a captured event are deltas).
#[no_mangle]
pub extern "system" fn Java_com_termux_pave_Native_pointerRelative(_: JNIEnv, _: JClass, dx: jfloat, dy: jfloat) {
    send(Input::PointerRelative { time: now(), dx: dx as f64, dy: dy as f64 });
}
