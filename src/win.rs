//! Wayfarer on Windows: the windows themselves, and the WebView2 pages inside them.
//! Pages report back through a queue, so nothing here is ever entered twice.
use crate::gfx::*;
use crate::model::*;
use crate::ui::*;
use crate::view::*;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::*;
use std::result::Result;
use windows::core::{w, Interface, BOOL, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_MOUSELEAVE: u32 = 0x02a3;
const NEWS: u32 = WM_APP + 1;
const CLASS: PCWSTR = w!("WayfarerWindow");
const OVER: PCWSTR = w!("WayfarerPopover");

/// What pages and the engine have to say. `u32` is the tab.
enum Ev {
    Made(u32, Option<ICoreWebView2Controller>, String),
    Url(u32, String),
    Title(u32, String),
    Load(u32, bool),
    /// Stopped without a page: cleaned up, called off, or a download after all
    Idle(u32),
    Fail(u32, String),
    Nav(u32),
    Icon(u32, Vec<u8>),
    Blocked(u32, String),
    Audio(u32),
    Zoom(u32, f32),
    Focus(u32),
    Blur,
    Full(u32),
    Shut(u32),
    Popup(u32, String, ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2Deferral),
    Key(Cmd),
    Dl(ICoreWebView2DownloadOperation, String),
    DlMove(u32),
    Crash(bool, u32),
    Exts(Vec<(ICoreWebView2BrowserExtension, Ext)>),
    ExtFail(String),
}
struct View {
    ctl: Option<ICoreWebView2Controller>,
    web: Option<ICoreWebView2>,
    /// Where to go once it exists
    want: Option<String>,
    popup: Option<(ICoreWebView2NewWindowRequestedEventArgs, ICoreWebView2Deferral)>,
    at: Option<RECT>,
    seen: Instant,
    asleep: bool,
}
struct Win {
    hwnd: HWND,
    over: HWND,
    app: App,
    c: Canvas,
    oc: Option<(Canvas, R)>,
    i: Input,
    on_over: bool,
    views: HashMap<u32, View>,
    /// The page on screen
    shown: u32,
    /// Whether the page has, or should get, the keyboard
    page_keys: bool,
    dirty: bool,
    last: Instant,
    high: u16,
    place: Option<(WINDOWPLACEMENT, isize)>,
    exts: Vec<ICoreWebView2BrowserExtension>,
    tracking: bool,
    clear: bool,
    born: Instant,
    shots: Vec<(u32, Instant)>,
    /// When another window came to the front
    lost: Option<Instant>,
    /// The keyboard came to the window and belongs to the page
    refocus: bool,
}
enum Env {
    None,
    Making,
    Ready(ICoreWebView2Environment),
    Failed(String),
}
thread_local! {
    static WINS: RefCell<HashMap<isize, Rc<RefCell<Win>>>> = Default::default();
    static NEWSQ: RefCell<VecDeque<(isize, Ev)>> = Default::default();
    static ENV: RefCell<Env> = const { RefCell::new(Env::None) };
    static STORE: RefCell<Option<Rc<Store>>> = const { RefCell::new(None) };
    static OPS: RefCell<HashMap<u32, ICoreWebView2DownloadOperation>> = Default::default();
    static QUIT: Cell<bool> = const { Cell::new(false) };
    static TASKBAR: RefCell<Option<ITaskbarList3>> = const { RefCell::new(None) };
}
/// Whether new versions of Wayfarer are wanted
static RENEW: AtomicBool = AtomicBool::new(true);
/// What the look for a new version found, for every window
static FRESH: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
static LEVEL: AtomicU8 = AtomicU8::new(2);
static GPC: AtomicU8 = AtomicU8::new(1);
/// Switches that pages' answers depend on: https first, clean links, no notification requests
static BITS: AtomicU8 = AtomicU8::new(7);
fn bits(d: &Data) {
    LEVEL.store(d.level, Relaxed);
    crate::ads::ON.store(d.ads, Relaxed);
    crate::ads::allow(&d.ads_ok);
    RENEW.store(d.update, Relaxed);
    GPC.store(d.gpc as u8, Relaxed);
    BITS.store(d.https as u8 | (d.strip as u8) << 1 | (d.no_notify as u8) << 2, Relaxed)
}
/// What helpers read from other browsers, for the window that asked
static HAULS: std::sync::Mutex<Vec<(isize, usize, std::result::Result<crate::bring::Haul, String>)>> = std::sync::Mutex::new(vec![]);
thread_local! {
    /// Sites you chose to visit without encryption, until Wayfarer closes
    static PLAIN: RefCell<std::collections::HashSet<String>> = Default::default();
}

fn say(hwnd: isize, e: Ev) {
    NEWSQ.with(|q| q.borrow_mut().push_back((hwnd, e)));
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as *mut _)), NEWS, WPARAM(0), LPARAM(0));
    }
}
/// Reads a string the engine hands out.
fn text(f: impl FnOnce(*mut PWSTR) -> windows::core::Result<()>) -> String {
    let mut p = PWSTR::null();
    match f(&mut p) {
        Ok(()) => take_pwstr(p),
        Err(_) => String::new(),
    }
}
fn flag(f: impl FnOnce(*mut BOOL) -> windows::core::Result<()>) -> bool {
    let mut b = BOOL(0);
    f(&mut b).is_ok() && b.as_bool()
}
fn log(s: &str) {
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir().join("startup.log")) {
        let _ = writeln!(f, "{} {s}", chrono::Local::now().format("%F %T"));
    }
}

/// `WAYFARER_TRACE=1` writes what happens to `startup.log`.
fn trace() -> bool {
    static T: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *T.get_or_init(|| std::env::var_os("WAYFARER_TRACE").is_some())
}

// ---------------------------------------------------------------- the page engine

type Create = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut core::ffi::c_void, *mut core::ffi::c_void) -> HRESULT;
/// Microsoft's small loader, which finds the engine installed with Windows. It travels inside this program.
fn loader() -> Result<Create, String> {
    const DLL: &[u8] = include_bytes!("../assets/app/WebView2Loader.dll");
    let p = dir().join("WebView2Loader.dll");
    if std::fs::read(&p).map_or(true, |b| b != DLL) {
        std::fs::write(&p, DLL).map_err(|e| format!("The page engine’s loader couldn’t be written: {e}"))?
    }
    unsafe {
        let m = LoadLibraryExW(&HSTRING::from(p.as_os_str()), None, LOAD_WITH_ALTERED_SEARCH_PATH).map_err(|e| e.message().to_string())?;
        let f = GetProcAddress(m, windows::core::s!("CreateCoreWebView2EnvironmentWithOptions")).ok_or("The page engine’s loader is damaged.")?;
        Ok(std::mem::transmute::<unsafe extern "system" fn() -> isize, Create>(f))
    }
}
const NO_ENGINE: &str = "Pages are drawn by Microsoft Edge WebView2, which isn’t installed on this computer. Windows 11 includes it; for Windows 10 it’s a free download from Microsoft.";
fn make_env() {
    if !ENV.with(|e| matches!(*e.borrow(), Env::None | Env::Failed(_))) {
        return;
    }
    ENV.with(|e| *e.borrow_mut() = Env::Making);
    let done = |r: Result<ICoreWebView2Environment, String>| {
        if let Err(e) = &r {
            log(e)
        }
        ENV.with(|e| {
            *e.borrow_mut() = match r {
                Ok(v) => Env::Ready(v),
                Err(s) => Env::Failed(s),
            }
        });
        for w in wins() {
            say(w, Ev::Blur)
        }
    };
    let run = || -> Result<(), String> {
        let f = loader()?;
        let o = CoreWebView2EnvironmentOptions::default();
        unsafe {
            o.set_are_browser_extensions_enabled(true);
            let (webrtc, crash) = STORE.with(|s| s.borrow().as_ref().map_or((true, true), |s| {
                let d = s.data.borrow();
                (d.webrtc, d.no_crash)
            }));
            let mut a = "--disable-features=msEdgeSidebarV2,msShoppingExp --autoplay-policy=user-gesture-required".to_string();
            if webrtc {
                a += " --force-webrtc-ip-handling-policy=default_public_interface_only"
            }
            o.set_additional_browser_arguments(a);
            // with this on the engine leaves its reports on this computer
            o.set_is_custom_crash_reporting_enabled(crash);
        }
        let o: ICoreWebView2EnvironmentOptions = o.into();
        let h = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |r, env| {
            done(match (r, env) {
                (Ok(()), Some(e)) => Ok(e),
                (Err(e), _) => Err(format!("The page engine didn’t start: {}", e.message())),
                _ => Err("The page engine didn’t start.".into()),
            });
            Ok(())
        }));
        let r = unsafe { f(PCWSTR::null(), HSTRING::from(dir().join("Engine").as_os_str()).as_ptr_pcwstr(), o.as_raw(), h.as_raw()) };
        if r == ERROR_FILE_NOT_FOUND.to_hresult() {
            return Err(NO_ENGINE.into());
        }
        r.ok().map_err(|e| format!("The page engine didn’t start: {}", e.message()))
    };
    if let Err(e) = run() {
        log(&e);
        ENV.with(|v| *v.borrow_mut() = Env::Failed(e));
        for w in wins() {
            say(w, Ev::Blur)
        }
    }
}
trait AsPcwstr {
    fn as_ptr_pcwstr(&self) -> PCWSTR;
}
impl AsPcwstr for HSTRING {
    fn as_ptr_pcwstr(&self) -> PCWSTR {
        PCWSTR(self.as_ptr())
    }
}
fn wins() -> Vec<isize> {
    WINS.with(|w| w.borrow().keys().copied().collect())
}
fn why(e: COREWEBVIEW2_WEB_ERROR_STATUS) -> Option<&'static str> {
    Some(match e {
        // stopped by the person, or by going elsewhere
        COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED | COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED => return None,
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "There’s no website at this address. Check it for typing mistakes, and check that you’re online.",
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "The site didn’t answer in time. It may be down, or your connection may have dropped.",
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "You’re offline. The page loads as soon as you try again with a connection.",
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT | COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => "The site refused the connection. It may be down for the moment.",
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => "The connection was cut while the page was loading.",
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED
        | COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID => "The site’s certificate isn’t valid, so there’s no telling who is really answering. Wayfarer stopped before sending anything.",
        COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => "The site keeps sending the page in circles.",
        _ => "The page couldn’t be loaded.",
    })
}
fn key_name(vk: u32) -> String {
    match VIRTUAL_KEY(vk as u16) {
        VK_LEFT => "left".into(),
        VK_RIGHT => "right".into(),
        VK_TAB => "tab".into(),
        VK_PRIOR => "pgup".into(),
        VK_NEXT => "pgdn".into(),
        VK_OEM_COMMA => ",".into(),
        VK_OEM_PLUS | VK_ADD => "=".into(),
        VK_OEM_MINUS | VK_SUBTRACT => "-".into(),
        VK_OEM_5 => "\\".into(),
        VK_F4 => "f4".into(),
        VK_F5 => "f5".into(),
        VK_F6 => "f6".into(),
        VK_F11 => "f11".into(),
        _ if (0x30..=0x39).contains(&vk) || (0x41..=0x5a).contains(&vk) => (vk as u8 as char).to_ascii_lowercase().to_string(),
        _ if (VK_NUMPAD0.0 as u32..=VK_NUMPAD9.0 as u32).contains(&vk) => (vk - VK_NUMPAD0.0 as u32).to_string(),
        _ => String::new(),
    }
}
fn held(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}
/// The command for a key that was just pressed.
fn command(vk: u32) -> Option<Cmd> {
    let (ctrl, shift, alt) = (held(VK_CONTROL), held(VK_SHIFT), held(VK_MENU));
    // AltGr types characters
    if ctrl && alt {
        return None;
    }
    shortcut(ctrl, shift, alt, &key_name(vk))
}
/// Wires a new page up. Everything that must be answered at once is answered here.
unsafe fn wire(hwnd: isize, id: u32, private: bool, ctl: &ICoreWebView2Controller, env: &ICoreWebView2Environment) -> windows::core::Result<ICoreWebView2> {
    let web = ctl.CoreWebView2()?;
    let s = web.Settings()?;
    s.SetIsBuiltInErrorPageEnabled(false)?;
    s.SetAreHostObjectsAllowed(false)?;
    s.SetIsWebMessageEnabled(false)?;
    if let Ok(s) = s.cast::<ICoreWebView2Settings6>() {
        let _ = s.SetIsSwipeNavigationEnabled(true);
    }
    if let Ok(c) = ctl.cast::<ICoreWebView2Controller3>() {
        let _ = c.SetBoundsMode(COREWEBVIEW2_BOUNDS_MODE_USE_RAW_PIXELS);
    }
    let mut t = 0i64;
    // where the tab itself is going, as opposed to what its page asks for
    let going: Rc<RefCell<String>> = Default::default();
    if GPC.load(Relaxed) == 1 {
        let _ = web.AddScriptToExecuteOnDocumentCreated(w!("if(!('globalPrivacyControl' in navigator)&&window.isSecureContext!==undefined){try{Object.defineProperty(Navigator.prototype,'globalPrivacyControl',{get(){return true},configurable:true,enumerable:true})}catch(e){}}"), None);
    }
    web.add_SourceChanged(&SourceChangedEventHandler::create(Box::new(move |w, _| {
        if let Some(w) = w {
            say(hwnd, Ev::Url(id, text(|p| w.Source(p))));
        }
        Ok(())
    })), &mut t)?;
    web.add_DocumentTitleChanged(&DocumentTitleChangedEventHandler::create(Box::new(move |w, _| {
        if let Some(w) = w {
            say(hwnd, Ev::Title(id, text(|p| w.DocumentTitle(p))));
        }
        Ok(())
    })), &mut t)?;
    web.add_HistoryChanged(&HistoryChangedEventHandler::create(Box::new(move |_, _| {
        say(hwnd, Ev::Nav(id));
        Ok(())
    })), &mut t)?;
    web.add_NavigationStarting(&NavigationStartingEventHandler::create(Box::new({ let going = going.clone(); move |w, a| {
        if let Some(a) = a {
            let u = text(|p| a.Uri(p));
            *going.borrow_mut() = u.clone();
            // pages may not send you to files on this computer
            if u.starts_with("file:") {
                return a.SetCancel(true);
            }
            let b = BITS.load(Relaxed);
            // a redirect is the site's own business, and may carry a form
            if !flag(|p| a.IsRedirected(p)) {
                let mut to = if b & 2 != 0 { clean(&u) } else { None };
                let at = to.as_deref().unwrap_or(&u);
                if b & 1 != 0 && at.starts_with("http:") {
                    let h = host(at);
                    if !local(&h) && !PLAIN.with(|p| p.borrow().contains(&h)) {
                        to = Some(at.replacen("http:", "https:", 1))
                    }
                }
                if let (Some(to), Some(w)) = (to, w) {
                    a.SetCancel(true)?;
                    say(hwnd, Ev::Url(id, to.clone()));
                    return w.Navigate(&HSTRING::from(to));
                }
            }
        }
        say(hwnd, Ev::Load(id, true));
        Ok(())
    }})), &mut t)?;
    web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(move |_, a| {
        if let Some(a) = a {
            if !flag(|p| a.IsSuccess(p)) {
                let mut e = COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN;
                let _ = a.WebErrorStatus(&mut e);
                let Some(y) = why(e) else {
                    say(hwnd, Ev::Idle(id));
                    return Ok(());
                };
                {
                    // a page with an error code of its own still shows itself
                    if e != COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN {
                        say(hwnd, Ev::Fail(id, y.into()))
                    }
                }
            }
        }
        say(hwnd, Ev::Load(id, false));
        Ok(())
    })), &mut t)?;
    web.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(move |_, a| {
        let Some(a) = a else { return Ok(()) };
        // pages may open tabs when you click something, not whenever they like
        if !flag(|p| a.IsUserInitiated(p)) {
            return a.SetHandled(true);
        }
        let d = a.GetDeferral()?;
        say(hwnd, Ev::Popup(id, text(|p| a.Uri(p)), a, d));
        Ok(())
    })), &mut t)?;
    web.add_WindowCloseRequested(&WindowCloseRequestedEventHandler::create(Box::new(move |_, _| {
        say(hwnd, Ev::Shut(id));
        Ok(())
    })), &mut t)?;
    web.add_ContainsFullScreenElementChanged(&ContainsFullScreenElementChangedEventHandler::create(Box::new(move |_, _| {
        say(hwnd, Ev::Full(id));
        Ok(())
    })), &mut t)?;
    web.add_ProcessFailed(&ProcessFailedEventHandler::create(Box::new(move |_, a| {
        let mut k = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
        if let Some(a) = a {
            let _ = a.ProcessFailedKind(&mut k);
        }
        match k {
            COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => say(hwnd, Ev::Crash(true, id)),
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => say(hwnd, Ev::Crash(false, id)),
            _ => {}
        }
        Ok(())
    })), &mut t)?;
    web.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(move |_, a| {
        if let Some(a) = a {
            let mut k = COREWEBVIEW2_PERMISSION_KIND::default();
            a.PermissionKind(&mut k)?;
            if k == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS && BITS.load(Relaxed) & 4 != 0 {
                return a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY);
            }
        }
        Ok(())
    })), &mut t)?;
    ctl.add_GotFocus(&FocusChangedEventHandler::create(Box::new(move |_, _| {
        say(hwnd, Ev::Focus(id));
        Ok(())
    })), &mut t)?;
    ctl.add_ZoomFactorChanged(&ZoomFactorChangedEventHandler::create(Box::new(move |c, _| {
        if let Some(c) = c {
            let mut z = 1f64;
            let _ = c.ZoomFactor(&mut z);
            say(hwnd, Ev::Zoom(id, z as f32))
        }
        Ok(())
    })), &mut t)?;
    ctl.add_AcceleratorKeyPressed(&AcceleratorKeyPressedEventHandler::create(Box::new(move |_, a| {
        let Some(a) = a else { return Ok(()) };
        let mut k = COREWEBVIEW2_KEY_EVENT_KIND::default();
        a.KeyEventKind(&mut k)?;
        if k != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && k != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN {
            return Ok(());
        }
        let mut vk = 0;
        a.VirtualKey(&mut vk)?;
        if let Some(c) = command(vk) {
            // the engine does these itself
            if !matches!(c, Cmd::Find | Cmd::Print | Cmd::ZoomIn | Cmd::ZoomOut | Cmd::ZoomOne) {
                a.SetHandled(true)?;
                say(hwnd, Ev::Key(c))
            }
        }
        Ok(())
    })), &mut t)?;
    // trackers never get to answer, or even to be asked
    web.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new({
        let env = env.clone();
        let web2 = web.clone();
        move |_, a| {
            let Some(a) = a else { return Ok(()) };
            let mut c = COREWEBVIEW2_WEB_RESOURCE_CONTEXT::default();
            a.ResourceContext(&mut c)?;
            let q = a.Request()?;
            if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT && GPC.load(Relaxed) == 1 {
                let _ = q.Headers()?.SetHeader(w!("Sec-GPC"), w!("1"));
            }
            let level = LEVEL.load(Relaxed);
            let u = text(|p| q.Uri(p));
            // a website is a website like any other when you go there yourself
            if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT && *going.borrow() == u {
                return Ok(());
            }
            let page = text(|p| web2.Source(p));
            let who = match tracker(&u) {
                Some((who, strict)) if level > 0 && (!strict || level > 1) && tracker(&page).is_none_or(|t| t.0 != who) => who.to_string(),
                _ if crate::ads::advert(&u, &page, kind(c)) => crate::ads::owner(&u),
                _ => return Ok(()),
            };
            let r = env.CreateWebResourceResponse(None::<&IStream>, 403, w!("Blocked"), w!("Access-Control-Allow-Origin: *"))?;
            a.SetResponse(&r)?;
            say(hwnd, Ev::Blocked(id, who));
            Ok(())
        }
    })), &mut t)?;
    let wide = web.cast::<ICoreWebView2_22>().ok();
    let filter = |u: &str, c: COREWEBVIEW2_WEB_RESOURCE_CONTEXT| {
        let u = HSTRING::from(u);
        let _ = match &wide {
            Some(w) => w.AddWebResourceRequestedFilterWithRequestSourceKinds(&u, c, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL),
            None => web.AddWebResourceRequestedFilter(&u, c),
        };
    };
    for (d, _) in trackers() {
        filter(&format!("*://{d}/*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
        filter(&format!("*://*.{d}/*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
    }
    filter("*", COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT);
    ad_filters(&web, crate::ads::ON.load(Relaxed));
    // the gaps that adverts leave close as soon as the page has a body, and again once everything is there
    web.add_ContentLoading(&ContentLoadingEventHandler::create(Box::new(|w, _| {
        if let Some(w) = w {
            let css = crate::ads::hide(&text(|p| w.Source(p)));
            if !css.is_empty() {
                let _ = w.ExecuteScript(&HSTRING::from(crate::ads::dress(&css)), None);
            }
        }
        Ok(())
    })), &mut t)?;
    if let Ok(w) = web.cast::<ICoreWebView2_2>() {
        w.add_DOMContentLoaded(&DOMContentLoadedEventHandler::create(Box::new(|w, _| {
            if let Some(w) = w {
                tidy_page(&w)
            }
            Ok(())
        })), &mut t)?;
    }
    web.add_NavigationCompleted(&NavigationCompletedEventHandler::create(Box::new(|w, _| {
        if let Some(w) = w {
            tidy_page(&w)
        }
        Ok(())
    })), &mut t)?;
    if let Ok(w) = web.cast::<ICoreWebView2_4>() {
        w.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(move |_, a| {
            if let Some(a) = a {
                a.SetHandled(true)?;
                say(hwnd, Ev::Dl(a.DownloadOperation()?, text(|p| a.ResultFilePath(p))))
            }
            Ok(())
        })), &mut t)?;
    }
    if let Ok(w) = web.cast::<ICoreWebView2_8>() {
        w.add_IsDocumentPlayingAudioChanged(&IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |_, _| {
            say(hwnd, Ev::Audio(id));
            Ok(())
        })), &mut t)?;
    }
    if let Ok(w) = web.cast::<ICoreWebView2_15>() {
        w.add_FaviconChanged(&FaviconChangedEventHandler::create(Box::new(move |w, _| {
            let Some(w) = w.and_then(|w| w.cast::<ICoreWebView2_15>().ok()) else { return Ok(()) };
            w.GetFavicon(COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, &GetFaviconCompletedHandler::create(Box::new(move |_, s| {
                if let Some(s) = s {
                    say(hwnd, Ev::Icon(id, drain(&s)))
                }
                Ok(())
            })))
        })), &mut t)?;
    }
    let _ = private;
    Ok(web)
}
/// Hides what is named like an advert on this very page.
fn tidy_page(w: &ICoreWebView2) {
    let page = text(|p| unsafe { w.Source(p) });
    if !crate::ads::ON.load(Relaxed) || !crate::ads::ready() || !page.starts_with("http") {
        return;
    }
    let w2 = w.clone();
    let _ = unsafe {
        w.ExecuteScript(&HSTRING::from(crate::ads::NAMES), &ExecuteScriptCompletedHandler::create(Box::new(move |_, names| {
            let css = crate::ads::hide_named(&page, &names);
            if !css.is_empty() && text(|p| w2.Source(p)) == page {
                let _ = w2.ExecuteScript(&HSTRING::from(crate::ads::dress(&css)), None);
            }
            Ok(())
        })))
    };
}
/// The parts of a page that adverts come as. Styles and fonts are never asked about.
const AD_KINDS: [COREWEBVIEW2_WEB_RESOURCE_CONTEXT; 7] = [
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET,
];
fn kind(c: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match c {
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH => "xmlhttprequest",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING => "ping",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_WEBSOCKET => "websocket",
        // the page itself is let through before this is asked
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "subdocument",
        _ => "other",
    }
}
/// Whether the engine tells us about every script and picture. Without ad blocking it has no need to.
fn ad_filters(web: &ICoreWebView2, on: bool) {
    let all = w!("*");
    let wide = web.cast::<ICoreWebView2_22>().ok();
    for c in AD_KINDS {
        unsafe {
            let _ = match (&wide, on) {
                (Some(w), true) => w.AddWebResourceRequestedFilterWithRequestSourceKinds(all, c, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL),
                (Some(w), false) => w.RemoveWebResourceRequestedFilterWithRequestSourceKinds(all, c, COREWEBVIEW2_WEB_RESOURCE_REQUEST_SOURCE_KINDS_ALL),
                (None, true) => web.AddWebResourceRequestedFilter(all, c),
                (None, false) => web.RemoveWebResourceRequestedFilter(all, c),
            };
        }
    }
}
/// Fetches a public file over HTTPS, with nothing sent along. Redirects are followed, never down to plain HTTP.
fn fetch(url: &str, max: usize) -> Option<Vec<u8>> {
    use windows::Win32::Networking::WinHttp::*;
    struct Net(*mut std::ffi::c_void);
    impl Drop for Net {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    let _ = WinHttpCloseHandle(self.0);
                }
            }
        }
    }
    let (host, path) = url.strip_prefix("https://")?.split_once('/')?;
    unsafe {
        let s = Net(WinHttpOpen(&HSTRING::from(concat!("Wayfarer/", env!("CARGO_PKG_VERSION"))), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0));
        if s.0.is_null() {
            return None;
        }
        let _ = WinHttpSetTimeouts(s.0, 10_000, 10_000, 15_000, 30_000);
        let c = Net(WinHttpConnect(s.0, &HSTRING::from(host), 443, 0));
        let q = Net(WinHttpOpenRequest(c.0, w!("GET"), &HSTRING::from(format!("/{path}")), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE));
        if q.0.is_null() {
            return None;
        }
        WinHttpSendRequest(q.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(q.0, std::ptr::null_mut()).ok()?;
        let (mut st, mut n) = (0u32, 4u32);
        let _ = WinHttpQueryHeaders(q.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut st as *mut _ as *mut _), &mut n, std::ptr::null_mut());
        if st != 200 {
            return None;
        }
        let (mut out, mut b) = (vec![], vec![0u8; 64 << 10]);
        loop {
            let mut got = 0;
            WinHttpReadData(q.0, b.as_mut_ptr() as *mut _, b.len() as u32, &mut got).ok()?;
            if got == 0 {
                return Some(out);
            }
            out.extend_from_slice(&b[..got as usize]);
            if out.len() > max {
                return None;
            }
        }
    }
}
/// Looks after the list of adverts and after Wayfarer's own version, aside from everything else.
fn caretaker() {
    std::thread::spawn(|| {
        if let Ok(me) = std::env::current_exe() {
            let _ = std::fs::remove_file(me.with_file_name("wayfarer.old.exe"));
        }
        let mut done = String::new();
        let mut first = true;
        loop {
            if crate::ads::ON.load(Relaxed) {
                crate::ads::keep(&dir(), |u| fetch(u, 20 << 20));
            }
            if std::mem::take(&mut first) {
                // pages first
                std::thread::sleep(Duration::from_secs(20))
            }
            if RENEW.load(Relaxed) {
                if let Some(r) = fetch(&crate::update::address(), 8 << 20).and_then(|b| crate::update::parse(&String::from_utf8_lossy(&b))).filter(|r| crate::update::newer(&r.version, crate::update::VERSION) && r.version != done) {
                    let ok = fetch(&r.url, 100 << 20).and_then(|z| crate::update::unpack(&z, &r.sha256)).and_then(|e| Some(crate::update::swap(&std::env::current_exe().ok()?, &e)));
                    let say = match ok {
                        Some(true) => {
                            done = r.version.clone();
                            format!("Version {} is ready and starts the next time you open Wayfarer", r.version)
                        }
                        Some(false) => format!("Version {} is out, but this folder can’t be changed. Get it from GitHub", r.version),
                        None => String::new(), // the next round tries again
                    };
                    if !say.is_empty() {
                        *FRESH.lock().unwrap() = Some(say);
                        for h in ALL.lock().unwrap().iter() {
                            let _ = unsafe { PostMessageW(Some(HWND(*h as *mut _)), NEWS, WPARAM(0), LPARAM(0)) };
                        }
                    }
                }
            }
            // a list that couldn't be had yet is asked for again sooner
            std::thread::sleep(Duration::from_secs(if crate::ads::ready() || !crate::ads::ON.load(Relaxed) { 6 * 3600 } else { 60 }))
        }
    });
}
/// Every window, for threads that have something to tell
static ALL: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(vec![]);
fn drain(s: &IStream) -> Vec<u8> {
    let (mut out, mut b) = (vec![], [0u8; 8192]);
    unsafe {
        let _ = s.Seek(0, STREAM_SEEK_SET, None);
        loop {
            let mut n = 0;
            let r = s.Read(b.as_mut_ptr() as *mut _, b.len() as u32, Some(&mut n));
            out.extend_from_slice(&b[..n as usize]);
            if r.is_err() || n == 0 || out.len() > 4_000_000 {
                return out;
            }
        }
    }
}

// ---------------------------------------------------------------- pictures

/// What the screen shows inside `q`, at 1/k of its size.
fn grab(q: RECT, k: i32) -> Option<Pixmap> {
    let (w, h) = ((q.right - q.left) / k, (q.bottom - q.top) / k);
    if w < 8 || h < 8 {
        return None;
    }
    unsafe {
        let sd = GetDC(None);
        let md = CreateCompatibleDC(Some(sd));
        let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let bm = CreateDIBSection(Some(md), &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok();
        let mut out = None;
        if let Some(bm) = bm {
            let old = SelectObject(md, bm.into());
            SetStretchBltMode(md, HALFTONE);
            if StretchBlt(md, 0, 0, w, h, Some(sd), q.left, q.top, w * k, h * k, SRCCOPY).as_bool() {
                let _ = GdiFlush();
                let s = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                let mut p = Pixmap::new(w as u32, h as u32);
                if let Some(p) = &mut p {
                    for (d, s) in p.data_mut().chunks_exact_mut(4).zip(s.chunks_exact(4)) {
                        d.copy_from_slice(&[s[2], s[1], s[0], 255])
                    }
                }
                out = p
            }
            SelectObject(md, old);
            let _ = DeleteObject(bm.into());
        }
        let _ = DeleteDC(md);
        ReleaseDC(None, sd);
        out
    }
}
fn bgra(s: &[u8], d: &mut [u32]) {
    for (d, s) in d.iter_mut().zip(s.chunks_exact(4)) {
        *d = u32::from_le_bytes([s[2], s[1], s[0], s[3]])
    }
}
/// Paints pieces straight onto a window.
fn paint(hwnd: HWND, f: impl FnOnce(&mut dyn FnMut(&[i32; 4], &Pixmap))) {
    unsafe {
        let d = GetDC(Some(hwnd));
        let mut buf: Vec<u32> = vec![];
        f(&mut |a, p| {
            let (w, h) = (p.width() as i32, p.height() as i32);
            buf.resize((w * h) as usize, 0);
            bgra(p.data(), &mut buf);
            let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
            SetDIBitsToDevice(d, a[0], a[1], w as u32, h as u32, 0, 0, 0, h as u32, buf.as_ptr() as *const _, &bi, DIB_RGB_COLORS);
        });
        ReleaseDC(Some(hwnd), d);
    }
}
/// Hands a layered window its picture and place.
fn layer(hwnd: HWND, at: POINT, p: &Pixmap) {
    let (w, h) = (p.width() as i32, p.height() as i32);
    unsafe {
        let sd = GetDC(None);
        let md = CreateCompatibleDC(Some(sd));
        let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() }, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        if let Ok(bm) = CreateDIBSection(Some(md), &bi, DIB_RGB_COLORS, &mut bits, None, 0) {
            bgra(p.data(), std::slice::from_raw_parts_mut(bits as *mut u32, (w * h) as usize));
            let old = SelectObject(md, bm.into());
            let b = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
            let _ = UpdateLayeredWindow(hwnd, None, Some(&at), Some(&SIZE { cx: w, cy: h }), Some(md), Some(&POINT::default()), COLORREF(0), Some(&b), ULW_ALPHA);
            SelectObject(md, old);
            let _ = DeleteObject(bm.into());
        }
        let _ = DeleteDC(md);
        ReleaseDC(None, sd);
    }
}

// ---------------------------------------------------------------- odds and ends of Windows

fn reg(root: HKEY, path: &str, name: &str) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut n = 2048u32;
    unsafe { RegGetValueW(root, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as *mut _), Some(&mut n)) }.ok().ok()?;
    Some(String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
}
fn reg_num(path: &str, name: &str) -> Option<u32> {
    let (mut v, mut n) = (0u32, 4u32);
    unsafe { RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(path), &HSTRING::from(name), RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as *mut _), Some(&mut n)) }.ok().ok()?;
    Some(v)
}
fn reg_set(path: &str, name: &str, v: &str) {
    let d: Vec<u16> = v.encode_utf16().chain([0]).collect();
    let name = HSTRING::from(name);
    unsafe {
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(path), if name.is_empty() { PCWSTR::null() } else { PCWSTR(name.as_ptr()) }, REG_SZ.0, Some(d.as_ptr() as *const _), d.len() as u32 * 2);
    }
}
fn system_dark() -> bool {
    reg_num(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme") == Some(0)
}
fn is_default() -> bool {
    reg(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\Shell\Associations\UrlAssociations\https\UserChoice", "ProgId").as_deref() == Some("WayfarerURL")
}
/// Tells Windows that Wayfarer is a browser, so it can be chosen in Settings.
fn register() {
    let Ok(exe) = std::env::current_exe() else { return };
    // inside Simple Shell the browser is a part of that program
    let part = if exe.file_stem().is_some_and(|s| s.eq_ignore_ascii_case("wayfarer")) { "" } else { " --wayfarer" };
    let exe = exe.to_string_lossy().to_string();
    let c = r"Software\Clients\StartMenuInternet\Wayfarer";
    reg_set(c, "", "Wayfarer");
    reg_set(&format!(r"{c}\DefaultIcon"), "", &format!("{exe},0"));
    reg_set(&format!(r"{c}\shell\open\command"), "", &format!("\"{exe}\"{part}"));
    let cap = format!(r"{c}\Capabilities");
    reg_set(&cap, "ApplicationName", "Wayfarer");
    reg_set(&cap, "ApplicationDescription", "A calm, private web browser");
    reg_set(&cap, "ApplicationIcon", &format!("{exe},0"));
    for s in ["http", "https"] {
        reg_set(&format!(r"{cap}\URLAssociations"), s, "WayfarerURL")
    }
    for s in [".htm", ".html"] {
        reg_set(&format!(r"{cap}\FileAssociations"), s, "WayfarerURL")
    }
    reg_set(r"Software\RegisteredApplications", "Wayfarer", &cap);
    let k = r"Software\Classes\WayfarerURL";
    reg_set(k, "", "Wayfarer");
    reg_set(&format!(r"{k}\DefaultIcon"), "", &format!("{exe},0"));
    reg_set(&format!(r"{k}\shell\open\command"), "", &format!("\"{exe}\"{part} \"%1\""));
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) }
}
fn open_with_windows(what: &str) {
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL);
    }
}
fn clip_get() -> Option<String> {
    unsafe {
        OpenClipboard(None).ok()?;
        let r = GetClipboardData(13).ok().and_then(|h| {
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if p.is_null() {
                return None;
            }
            let n = (0..GlobalSize(g) / 2).take_while(|i| *p.add(*i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(g);
            Some(s)
        });
        let _ = CloseClipboard();
        r
    }
}
fn clip_set(s: &str) {
    let d: Vec<u16> = s.encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, d.len() * 2) {
            let p = GlobalLock(g) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(d.as_ptr(), p, d.len());
                let _ = GlobalUnlock(g);
                let _ = SetClipboardData(13, Some(HANDLE(g.0)));
            }
        }
        let _ = CloseClipboard();
    }
}
/// Simple Shell's look, and whether it runs in lite mode, if it has been used on this computer.
fn shell_look() -> Option<(String, bool)> {
    let p = std::path::PathBuf::from(std::env::var_os("APPDATA")?).join("SimpleShell").join("config.json");
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(p).ok()?).ok()?;
    Some((v.get("look").and_then(|l| l.as_str()).unwrap_or("GoldenGate").to_string(), v.get("lite").and_then(|l| l.as_bool()).unwrap_or(false)))
}
fn pick_folder(owner: HWND) -> Option<String> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        d.SetTitle(w!("Choose the extension’s folder")).ok()?;
        d.Show(Some(owner)).ok()?;
        Some(take_pwstr(d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?))
    }
}

// ---------------------------------------------------------------- a window

impl Win {
    fn raw(&self) -> isize {
        self.hwnd.0 as isize
    }
    fn view(&mut self, id: u32) {
        if self.views.contains_key(&id) {
            return;
        }
        self.views.insert(id, View { ctl: None, web: None, want: None, popup: None, at: None, seen: Instant::now(), asleep: false });
        self.build(id)
    }
    /// Asks the engine for a page, as soon as there is an engine.
    fn build(&mut self, id: u32) {
        let env = ENV.with(|e| match &*e.borrow() {
            Env::Ready(v) => Ok(Some(v.clone())),
            Env::Failed(s) => Err(s.clone()),
            _ => Ok(None),
        });
        let hwnd = self.raw();
        match env {
            Err(s) => {
                self.views.remove(&id);
                self.app.on_fail(id, &s);
            }
            Ok(None) => make_env(),
            Ok(Some(env)) => unsafe {
                let h = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |r, c| {
                    say(hwnd, Ev::Made(id, c, r.err().map_or(String::new(), |e| e.message().to_string())));
                    Ok(())
                }));
                let r = match env.cast::<ICoreWebView2Environment10>() {
                    Ok(e) => e.CreateCoreWebView2ControllerOptions().and_then(|o| {
                        o.SetIsInPrivateModeEnabled(self.app.private)?;
                        if let Ok(o) = o.cast::<ICoreWebView2ControllerOptions3>() {
                            // no white flash before a dark page
                            let _ = o.SetDefaultBackgroundColor(self.back());
                        }
                        e.CreateCoreWebView2ControllerWithOptions(self.hwnd, &o, &h)
                    }),
                    Err(e) if self.app.private => Err(e),
                    Err(_) => env.CreateCoreWebView2Controller(self.hwnd, &h),
                };
                if let Err(e) = r {
                    self.views.remove(&id);
                    self.app.on_fail(id, &format!("The page engine didn’t start: {}", e.message()))
                }
            },
        }
    }
    fn back(&self) -> COREWEBVIEW2_COLOR {
        let v = if self.app.is_dark() { 0x1c } else { 0xff };
        COREWEBVIEW2_COLOR { A: 255, R: v, G: v, B: v }
    }
    /// Privacy and colors, for the profile all of a kind of window share.
    fn profile(&self, web: &ICoreWebView2) {
        let d = self.app.s.data.borrow();
        unsafe {
            let Ok(p) = web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()) else { return };
            let _ = p.SetPreferredColorScheme(match d.look {
                Look::Auto => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
                Look::Light => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
                Look::Dark => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
            });
            if let Ok(p) = p.cast::<ICoreWebView2Profile3>() {
                let level = std::env::var("WAYFARER_ENGINE_LEVEL").ok().and_then(|v| v.parse().ok()).unwrap_or(d.level);
                let _ = p.SetPreferredTrackingPreventionLevel(match level {
                    9 => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_NONE,
                    // on its strictest the engine stops things before Wayfarer sees them, and says
                    // nothing; Wayfarer's own list does that part, and counts
                    0 | 1 => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BASIC,
                    3 => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_STRICT,
                    _ => COREWEBVIEW2_TRACKING_PREVENTION_LEVEL_BALANCED,
                });
            }
            if let Ok(p) = p.cast::<ICoreWebView2Profile6>() {
                let _ = p.SetIsPasswordAutosaveEnabled(d.passwords && !self.app.private);
            }
        }
    }
    /// Settings each page has for itself.
    fn manners(&self, web: &ICoreWebView2) {
        let d = self.app.s.data.borrow();
        unsafe {
            if let Ok(s) = web.Settings() {
                let _ = s.SetIsScriptEnabled(!d.no_js);
                if let Ok(s) = s.cast::<ICoreWebView2Settings8>() {
                    let _ = s.SetIsReputationCheckingRequired(d.smart);
                }
            }
        }
    }
    fn any_web(&self) -> Option<ICoreWebView2> {
        self.views.values().find_map(|v| v.web.clone())
    }
    fn web(&self, id: u32) -> Option<ICoreWebView2> {
        self.views.get(&id)?.web.clone()
    }
    fn act(&mut self, a: Act) {
        unsafe {
            match a {
                Act::Go(id, url) => {
                    // an http address typed or chosen after the encrypted one failed is meant
                    if url.starts_with("http:") && self.app.tab(id).is_some_and(|t| t.plain) {
                        PLAIN.with(|p| p.borrow_mut().insert(host(&url)));
                    }
                    self.view(id);
                    let u = HSTRING::from(&url);
                    if let Some(v) = self.views.get_mut(&id) {
                        match &v.web {
                            Some(w) => {
                                if w.Navigate(&u).is_err() {
                                    self.app.on_fail(id, "This isn’t an address Wayfarer can open.")
                                }
                            }
                            None => v.want = Some(url),
                        }
                    }
                }
                Act::Back(id) => drop(self.web(id).map(|w| w.GoBack())),
                Act::Fwd(id) => drop(self.web(id).map(|w| w.GoForward())),
                Act::Reload(id) => match self.web(id) {
                    Some(w) => drop(w.Reload()),
                    None => {
                        if let Some(u) = self.app.tab(id).map(|t| t.url.clone()) {
                            self.act(Act::Go(id, u))
                        }
                    }
                },
                Act::Stop(id) => {
                    if let Some(w) = self.web(id) {
                        let _ = w.Stop();
                    }
                    if let Some(t) = self.app.tab(id) {
                        t.load = false
                    }
                }
                Act::Drop(id) => {
                    if let Some(v) = self.views.remove(&id) {
                        if let Some(c) = v.ctl {
                            let _ = c.Close();
                        }
                    }
                    if self.shown == id {
                        self.shown = 0
                    }
                }
                Act::Mute(id, m) => drop(self.web(id).and_then(|w| w.cast::<ICoreWebView2_8>().ok()).map(|w| w.SetIsMuted(m))),
                Act::Zoom(id, z) => drop(self.views.get(&id).and_then(|v| v.ctl.as_ref()).map(|c| c.SetZoomFactor(z as f64))),
                Act::Print(id) => drop(self.web(id).and_then(|w| w.cast::<ICoreWebView2_16>().ok()).map(|w| w.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER))),
                Act::Find(id) => self.find(id),
                Act::Window { url, private } => open_later(url, private),
                Act::Min => drop(ShowWindow(self.hwnd, SW_MINIMIZE)),
                Act::Max => drop(ShowWindow(self.hwnd, if IsZoomed(self.hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE })),
                Act::Full => self.full(!self.app.full),
                Act::Close => drop(PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0))),
                Act::DlOpen(id) | Act::DlShow(id) => {
                    let Some(p) = self.app.s.dls.borrow().iter().find(|d| d.id == id).map(|d| d.path.clone()) else { return };
                    if !std::path::Path::new(&p).exists() {
                        self.app.toast = Some(("The file has been moved or deleted".into(), 2.5));
                    } else if matches!(a, Act::DlOpen(_)) {
                        open_with_windows(&p)
                    } else {
                        ShellExecuteW(None, w!("open"), w!("explorer.exe"), &HSTRING::from(format!("/select,\"{p}\"")), None, SW_SHOWNORMAL);
                    }
                }
                Act::DlStop(id) => drop(OPS.with(|o| o.borrow().get(&id).cloned()).map(|o| o.Cancel())),
                Act::ClearData => match self.any_web() {
                    Some(w) => clear(&w),
                    // it takes a page to ask the engine, so make one for a moment
                    None => {
                        self.clear = true;
                        self.view(0)
                    }
                },
                Act::Default => {
                    register();
                    open_with_windows("ms-settings:defaultapps?registeredAppUser=Wayfarer")
                }
                Act::Page => {
                    self.page_keys = true;
                    self.keys()
                }
                Act::Take => {
                    self.page_keys = false;
                    self.keys()
                }
                Act::Copy(s) => clip_set(&s),
                Act::Level => {
                    let d = self.app.s.data.borrow();
                    bits(&d);
                    drop(d);
                    if let Some(w) = self.any_web() {
                        self.profile(&w)
                    }
                    let on = crate::ads::ON.load(Relaxed);
                    for w in self.views.values().filter_map(|v| v.web.as_ref()) {
                        self.manners(w);
                        ad_filters(w, false);
                        if on {
                            ad_filters(w, true)
                        }
                    }
                    self.frame_color()
                }
                Act::Engine => open_with_windows("https://developer.microsoft.com/microsoft-edge/webview2/consumer/"),
                Act::Bring(i) => {
                    if let Some(f) = self.app.found.get_mut(i) {
                        (f.1, f.2) = ("Reading…".into(), true);
                        let (s, h) = (f.0.clone(), self.raw());
                        std::thread::spawn(move || {
                            let r = crate::bring::read(&s);
                            HAULS.lock().unwrap().push((h, i, r));
                            let _ = PostMessageW(Some(HWND(h as *mut _)), NEWS, WPARAM(0), LPARAM(0));
                        });
                    }
                }
                Act::ExtAdd => {
                    let h = self.raw();
                    // the dialog runs its own loop, so it has to come after this turn
                    say(h, Ev::ExtFail("\0pick".into()))
                }
                Act::ExtDrop(id) => {
                    if let Some(e) = self.exts.iter().find(|e| text(|p| e.Id(p)) == id) {
                        let h = self.raw();
                        let _ = e.Remove(&BrowserExtensionRemoveCompletedHandler::create(Box::new(move |_| {
                            say(h, Ev::ExtFail(String::new()));
                            Ok(())
                        })));
                    }
                }
                Act::ExtOn(id, on) => {
                    if let Some(e) = self.exts.iter().find(|e| text(|p| e.Id(p)) == id) {
                        let h = self.raw();
                        let _ = e.Enable(on, &BrowserExtensionEnableCompletedHandler::create(Box::new(move |_| {
                            say(h, Ev::ExtFail(String::new()));
                            Ok(())
                        })));
                    }
                }
            }
        }
    }
    /// The engine's own find bar.
    fn find(&mut self, id: u32) {
        self.page_keys = true;
        self.keys();
        let ok = unsafe {
            (|| -> windows::core::Result<()> {
                let w = self.web(id).ok_or(windows::core::Error::from(E_FAIL))?;
                let o = ENV.with(|e| match &*e.borrow() {
                    Env::Ready(v) => v.cast::<ICoreWebView2Environment15>(),
                    _ => Err(E_FAIL.into()),
                })?.CreateFindOptions()?;
                w.cast::<ICoreWebView2_28>()?.Find()?.Start(&o, &FindStartCompletedHandler::create(Box::new(|_| Ok(()))))
            })()
        };
        if ok.is_err() {
            // older engines answer to the keyboard only
            let k = |vk: VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
            unsafe {
                SendInput(&[k(VK_CONTROL, false), k(VK_F, false), k(VK_F, true), k(VK_CONTROL, true)], std::mem::size_of::<INPUT>() as i32);
            }
        }
    }
    /// Puts the keyboard where it belongs, if this window is the one in use.
    fn keys(&mut self) {
        unsafe {
            if GetForegroundWindow() != self.hwnd {
                return;
            }
            if self.page_keys {
                if let Some(c) = self.views.get(&self.app.cur).and_then(|v| v.ctl.as_ref()).filter(|_| self.shown == self.app.cur) {
                    let _ = c.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
                }
            } else {
                let _ = SetFocus(Some(self.hwnd));
            }
        }
    }
    fn full(&mut self, on: bool) {
        if on == self.app.full {
            return;
        }
        self.app.full = on;
        self.dirty = true;
        unsafe {
            if on {
                let mut p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(self.hwnd, &mut p);
                let style = GetWindowLongPtrW(self.hwnd, GWL_STYLE);
                self.place = Some((p, style));
                let mut m = MONITORINFO { cbSize: 40, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut m);
                let r = m.rcMonitor;
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style & !(WS_OVERLAPPEDWINDOW.0 as isize));
                let _ = SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED | SWP_NOZORDER);
            } else if let Some((p, style)) = self.place.take() {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, style);
                let _ = SetWindowPlacement(self.hwnd, &p);
                let _ = SetWindowPos(self.hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE);
            }
        }
    }
    fn frame_color(&self) {
        unsafe {
            let d = BOOL(self.app.is_dark() as i32);
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &d as *const _ as *const _, 4);
        }
        for v in self.views.values() {
            if let Some(c) = v.ctl.as_ref().and_then(|c| c.cast::<ICoreWebView2Controller2>().ok()) {
                let _ = unsafe { c.SetDefaultBackgroundColor(self.back()) };
            }
        }
    }
    /// The page area in window pixels.
    fn hole(&self, q: R) -> RECT {
        let k = self.app.scale;
        RECT { left: (q.x * k).round() as i32, top: (q.y * k).round() as i32, right: (q.right() * k).round() as i32, bottom: (q.bottom() * k).round() as i32 }
    }
    fn to_screen(&self, r: RECT) -> RECT {
        let mut p = POINT::default();
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut p);
        }
        RECT { left: r.left + p.x, top: r.top + p.y, right: r.right + p.x, bottom: r.bottom + p.y }
    }
    /// A picture of the page on screen, for the tab overview.
    fn shoot(&mut self) {
        let id = self.shown;
        let Some(v) = self.views.get(&id) else { return };
        let Some(at) = v.at else { return };
        if !unsafe { GetForegroundWindow() == self.hwnd } || self.oc.is_some() {
            return;
        }
        let k = ((at.right - at.left) / 640).max(1);
        if let Some(p) = grab(self.to_screen(at), k) {
            if let Some(t) = self.app.tab(id) {
                t.shot = Some(Arc::new(p))
            }
        }
    }
    /// Shows the chosen page in its place and hides the others.
    fn sync(&mut self) {
        let hole = self.app.hole();
        let cur = self.app.cur;
        let want = if hole.is_some() { cur } else { 0 };
        if want != self.shown && self.shown != 0 {
            self.shoot();
            if let Some(v) = self.views.get_mut(&self.shown) {
                v.seen = Instant::now();
                if let Some(c) = &v.ctl {
                    unsafe {
                        let _ = c.SetIsVisible(false);
                    }
                }
            }
            self.shown = 0
        }
        let Some(q) = hole else { return };
        if !self.views.contains_key(&cur) {
            // a tab brought back from last time loads when it is first looked at
            if let Some(u) = self.app.now().map(|t| t.url.clone()) {
                self.act(Act::Go(cur, u))
            }
        }
        let r = self.hole(q);
        let Some(v) = self.views.get_mut(&cur) else { return };
        let Some(c) = &v.ctl else { return };
        unsafe {
            if v.at != Some(r) {
                v.at = Some(r);
                let _ = c.SetBounds(r);
            }
            if self.shown != cur {
                self.shown = cur;
                if std::mem::take(&mut v.asleep) {
                    if let Some(w) = v.web.as_ref().and_then(|w| w.cast::<ICoreWebView2_3>().ok()) {
                        let _ = w.Resume();
                    }
                }
                if let Some(w) = v.web.as_ref().and_then(|w| w.cast::<ICoreWebView2_19>().ok()) {
                    let _ = w.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
                }
                let _ = c.SetIsVisible(true);
                self.shots.push((cur, Instant::now() + Duration::from_millis(900)));
                if self.page_keys {
                    self.keys()
                }
            }
        }
    }
    fn news(&mut self, e: Ev) {
        self.dirty = true;
        if trace() {
            log(&match &e {
                Ev::Made(i, c, s) => format!("made {i} {} {s}", c.is_some()),
                Ev::Url(i, s) | Ev::Title(i, s) | Ev::Fail(i, s) | Ev::Popup(i, s, ..) => format!("tab {i}: {s}"),
                Ev::Load(i, on) => format!("load {i} {on}"),
                Ev::Blocked(i, s) => format!("blocked {i} {s}"),
                Ev::Icon(i, b) => format!("icon {i} {} bytes", b.len()),
                Ev::Key(c) => format!("key {c:?}"),
                Ev::Dl(_, s) => format!("download {s}"),
                Ev::Audio(i) | Ev::Focus(i) | Ev::Full(i) | Ev::Nav(i) | Ev::Shut(i) | Ev::DlMove(i) | Ev::Idle(i) => format!("event {i}"),
                Ev::Zoom(i, z) => format!("zoom {i} {z}"),
                Ev::Exts(v) => format!("extensions {:?}", v.iter().map(|e| &e.1.name).collect::<Vec<_>>()),
                Ev::ExtFail(s) => format!("extension: {s}"),
                Ev::Crash(w, i) => format!("crash {i} {w}"),
                Ev::Blur => "engine".into(),
            })
        }
        match e {
            Ev::Made(id, c, err) => {
                let env = ENV.with(|e| if let Env::Ready(v) = &*e.borrow() { Some(v.clone()) } else { None });
                if !self.views.contains_key(&id) {
                    // closed before it was ready
                    if let Some(c) = c {
                        let _ = unsafe { c.Close() };
                    }
                    return;
                }
                let (Some(c), Some(env)) = (c, env) else {
                    self.views.remove(&id);
                    log(&format!("page: {err}"));
                    return self.app.on_fail(id, "The page engine didn’t start. Try again in a moment.");
                };
                let hwnd = self.raw();
                match unsafe { wire(hwnd, id, self.app.private, &c, &env) } {
                    Ok(web) => {
                        self.profile(&web);
                        self.manners(&web);
                        if self.app.engine.is_empty() {
                            self.app.engine = text(|p| unsafe { env.BrowserVersionString(p) })
                        }
                        unsafe {
                            let _ = c.SetIsVisible(false);
                        }
                        let v = self.views.get_mut(&id).unwrap();
                        v.ctl = Some(c);
                        v.web = Some(web.clone());
                        unsafe {
                            if let Some((a, d)) = v.popup.take() {
                                let _ = a.SetNewWindow(&web);
                                let _ = a.SetHandled(true);
                                let _ = d.Complete();
                            } else if let Some(u) = v.want.take() {
                                let _ = web.Navigate(&HSTRING::from(u));
                            }
                        }
                        if self.exts.is_empty() {
                            self.list_exts(&web)
                        }
                        if let Some(f) = EXTRA.with(|x| x.borrow_mut().take()) {
                            self.add_ext(f)
                        }
                        if std::mem::take(&mut self.clear) {
                            clear(&web)
                        }
                    }
                    Err(e) => {
                        log(&format!("page: {e}"));
                        self.app.on_fail(id, "The page engine is too old. Update Microsoft Edge WebView2 and try again.")
                    }
                }
            }
            Ev::Url(id, u) => self.app.on_url(id, &u),
            Ev::Title(id, t) => self.app.on_title(id, &t),
            Ev::Load(id, on) => {
                self.app.on_load(id, on);
                if !on && id == self.app.cur {
                    self.shots.push((id, Instant::now() + Duration::from_millis(700)))
                }
            }
            Ev::Idle(id) => {
                if let Some(t) = self.app.tab(id) {
                    t.load = false
                }
            }
            Ev::Fail(id, s) => self.app.on_fail(id, &s),
            Ev::Nav(id) => {
                if let (Some(w), Some(t)) = (self.web(id), self.app.tab(id)) {
                    t.back = flag(|p| unsafe { w.CanGoBack(p) });
                    t.fwd = flag(|p| unsafe { w.CanGoForward(p) })
                }
            }
            Ev::Icon(id, b) => {
                let private = self.app.private;
                let Some(p) = decode(&b, 128).map(Arc::new) else { return };
                let s = self.app.s.clone();
                let Some(t) = self.app.tab(id) else { return };
                t.icon = Some(p.clone());
                let h = host(&t.url);
                // the larger of the icons a site offers is the one to keep
                if !private && s.icon(&h).is_none_or(|o| o.width() <= p.width()) {
                    if let Some(f) = icon_file(&h) {
                        let _ = std::fs::create_dir_all(f.parent().unwrap());
                        let _ = std::fs::write(f, &b);
                    }
                    s.icons.borrow_mut().insert(h, Some(p));
                }
            }
            Ev::Blocked(id, who) => self.app.on_blocked(id, &who),
            Ev::Audio(id) => {
                if let (Some(w), Some(t)) = (self.web(id).and_then(|w| w.cast::<ICoreWebView2_8>().ok()), self.app.tab(id)) {
                    t.audio = flag(|p| unsafe { w.IsDocumentPlayingAudio(p) })
                }
            }
            Ev::Zoom(id, z) => {
                if let Some(t) = self.app.tab(id) {
                    t.zoom = z
                }
            }
            Ev::Focus(id) => {
                if id == self.app.cur && self.shown == id {
                    self.page_keys = true;
                    self.app.page_focus()
                }
            }
            Ev::Blur => {
                // the engine is ready, or won't be
                let wait: Vec<u32> = self.views.iter().filter(|v| v.1.ctl.is_none()).map(|v| *v.0).collect();
                for id in wait {
                    self.build(id)
                }
            }
            Ev::Full(id) => {
                if let Some(w) = self.web(id).filter(|_| id == self.app.cur) {
                    self.full(flag(|p| unsafe { w.ContainsFullScreenElement(p) }))
                }
            }
            Ev::Shut(id) => self.app.close(id),
            Ev::Popup(from, url, a, d) => {
                let id = self.app.open("", Some(from), false);
                if let Some(t) = self.app.tab(id) {
                    t.url = if url.starts_with("http") { url } else { "https://about.blank/".into() };
                    t.load = true
                }
                self.app.mem.focus = 0;
                self.page_keys = true;
                self.views.insert(id, View { ctl: None, web: None, want: None, popup: Some((a, d)), at: None, seen: Instant::now(), asleep: false });
                self.build(id);
                self.app.acts.retain(|a| *a != Act::Take)
            }
            Ev::Key(c) => {
                self.app.run(c);
            }
            Ev::Dl(op, path) => {
                let id = self.app.s.id();
                let name = path.rsplit(['\\', '/']).next().unwrap_or("Download").to_string();
                let mut total = -1i64;
                let hwnd = self.raw();
                unsafe {
                    let _ = op.TotalBytesToReceive(&mut total);
                    let mut t = 0;
                    let _ = op.add_BytesReceivedChanged(&BytesReceivedChangedEventHandler::create(Box::new(move |_, _| {
                        say(hwnd, Ev::DlMove(id));
                        Ok(())
                    })), &mut t);
                    let _ = op.add_StateChanged(&StateChangedEventHandler::create(Box::new(move |_, _| {
                        say(hwnd, Ev::DlMove(id));
                        Ok(())
                    })), &mut t);
                }
                OPS.with(|o| o.borrow_mut().insert(id, op));
                self.app.s.dls.borrow_mut().push(Dl { id, name, path, got: 0, total, state: DlState::Run, private: self.app.private });
                self.app.run(Cmd::Downloads);
                say(hwnd, Ev::DlMove(id))
            }
            Ev::DlMove(id) => {
                let Some(op) = OPS.with(|o| o.borrow().get(&id).cloned()) else { return };
                let mut d = self.app.s.dls.borrow_mut();
                let Some(d) = d.iter_mut().find(|d| d.id == id) else { return };
                unsafe {
                    let _ = op.BytesReceived(&mut d.got);
                    let mut s = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
                    let _ = op.State(&mut s);
                    d.state = match s {
                        COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED => DlState::Done,
                        COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED => {
                            let mut y = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE;
                            let _ = op.InterruptReason(&mut y);
                            DlState::Fail(match y {
                                COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED => "Canceled",
                                COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE => "The disk is full",
                                COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY => "Stopped: the file isn’t safe",
                                COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT | COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED => "The connection was lost",
                                _ => "It couldn’t be finished",
                            }.into())
                        }
                        _ => DlState::Run,
                    }
                }
                if d.state != DlState::Run {
                    OPS.with(|o| o.borrow_mut().remove(&id));
                }
            }
            Ev::Crash(whole, id) => {
                if whole {
                    log("the page engine quit");
                    ENV.with(|e| *e.borrow_mut() = Env::None);
                    let all: Vec<u32> = self.views.drain().map(|v| v.0).collect();
                    self.shown = 0;
                    for id in all {
                        self.app.on_fail(id, "The page engine quit unexpectedly.")
                    }
                } else {
                    self.app.on_fail(id, "This page used up its strength and quit. Other tabs aren’t affected.")
                }
            }
            Ev::Exts(v) => {
                self.app.exts = v.iter().map(|e| e.1.clone()).collect();
                self.exts = v.into_iter().map(|e| e.0).collect()
            }
            Ev::ExtFail(s) if s == "\0pick" => {}
            Ev::ExtFail(s) => {
                if !s.is_empty() {
                    self.app.toast = Some((s, 3.))
                }
                if let Some(w) = self.any_web() {
                    self.list_exts(&w)
                }
            }
        }
    }
    fn list_exts(&self, web: &ICoreWebView2) {
        let h = self.raw();
        unsafe {
            let Ok(p) = web.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile7>()) else { return };
            let _ = p.GetBrowserExtensions(&ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |_, l| {
                let Some(l) = l else { return Ok(()) };
                let mut n = 0;
                l.Count(&mut n)?;
                let mut v = vec![];
                for i in 0..n {
                    let e = l.GetValueAtIndex(i)?;
                    let x = Ext { id: text(|p| e.Id(p)), name: text(|p| e.Name(p)), on: flag(|p| e.IsEnabled(p)) };
                    // the engine lists parts of itself too
                    if !x.name.starts_with("Microsoft ") && !x.name.is_empty() {
                        v.push((e, x))
                    }
                }
                say(h, Ev::Exts(v));
                Ok(())
            })));
        }
    }
    fn add_ext(&mut self, folder: String) {
        let h = self.raw();
        let Some(p) = self.any_web().and_then(|w| unsafe { w.cast::<ICoreWebView2_13>().ok()?.Profile().ok()?.cast::<ICoreWebView2Profile7>().ok() }) else {
            self.app.toast = Some(("Open a website first, then add the extension".into(), 3.));
            return;
        };
        if !std::path::Path::new(&folder).join("manifest.json").exists() {
            self.app.toast = Some(("There’s no extension in that folder".into(), 3.));
            return;
        }
        let r = unsafe {
            p.AddBrowserExtension(&HSTRING::from(folder), &ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |r, _| {
                say(h, Ev::ExtFail(if r.is_err() { "The extension couldn’t be added".into() } else { "Extension added".into() }));
                Ok(())
            })))
        };
        if r.is_err() {
            self.app.toast = Some(("The extension couldn’t be added".into(), 3.))
        }
    }

    // ------------------------------------------------------------ drawing
    fn tick(&mut self) {
        let mut rc = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
            if IsIconic(self.hwnd).as_bool() || rc.right < 40 {
                self.dirty = false;
                self.i.end();
                return;
            }
            self.app.maxed = IsZoomed(self.hwnd).as_bool();
        }
        let dt = self.last.elapsed().as_secs_f32().clamp(0.001, 0.05);
        self.last = Instant::now();
        self.dirty = false;
        let k = self.app.scale;
        let (w, h) = (rc.right as u32, rc.bottom as u32);
        if self.c.size() != (w, h) || self.c.s != k {
            self.c = Canvas::lean(w, h, k);
            if self.app.pop.is_some() {
                self.app.shut()
            }
        }
        (self.app.w, self.app.h) = (w as f32 / k, h as f32 / k);
        self.i.shift = held(VK_SHIFT);
        self.i.ctrl = held(VK_CONTROL);
        // a page about to be covered or left is photographed first
        if self.app.overview && self.shown != 0 {
            self.sync()
        }
        let had = self.app.pop.is_some();
        let mut i = self.i.clone();
        i.inside &= !self.on_over;
        self.app.frame(&mut self.c, &i, dt);
        if !had && self.app.pop.is_some() {
            // the button that opened it is not a press beside it
            i.pressed = false
        }
        if self.app.pop.is_some() {
            i.inside = self.on_over;
            i.mouse = self.i.mouse;
            self.popover(&i, dt)
        }
        if self.app.pop.is_none() {
            self.hide_over()
        }
        self.i.end();
        self.sync();
        let (hwnd, c) = (self.hwnd, &mut self.c);
        paint(hwnd, |to| {
            c.flush_to(to);
        });
        for _ in 0..4 {
            let acts = std::mem::take(&mut self.app.acts);
            if acts.is_empty() {
                break;
            }
            self.dirty = true;
            for a in acts {
                self.act(a)
            }
        }
        if self.tracking && self.i.down {
            self.dirty |= self.app.anim
        }
    }
    fn popover(&mut self, i: &Input, dt: f32) {
        let k = self.app.scale;
        let mut p = POINT::default();
        let mut rc = RECT::default();
        unsafe {
            let _ = ClientToScreen(self.hwnd, &mut p);
            let _ = GetClientRect(self.hwnd, &mut rc);
        }
        if std::mem::take(&mut self.app.stale) {
            // an eighth of the size is plenty for glass, and too small to read letters in
            if let Some(s) = grab(self.to_screen(rc), 8) {
                self.app.snap = Backdrop::scaled(&Arc::new(s), 0., 0., 22. * k, 8.)
            }
        }
        // the panel can change size while it draws, so its place is asked for first
        let Some(q) = self.app.over_rect() else { return };
        if self.oc.as_ref().is_none_or(|o| o.1 != q || o.0.s != k) {
            let mut c = Canvas::recording((q.w * k).ceil() as u32, (q.h * k).ceil() as u32, k);
            c.origin(q.x, q.y);
            self.oc = Some((c, q))
        }
        let (mut c, q) = self.oc.take().unwrap();
        self.app.over(&mut c, i, dt);
        let first = !unsafe { IsWindowVisible(self.over) }.as_bool();
        if !c.flush().is_empty() || first {
            layer(self.over, POINT { x: p.x + (q.x * k).round() as i32, y: p.y + (q.y * k).round() as i32 }, &c.px);
        }
        if first && self.app.pop.is_some() {
            unsafe {
                let _ = SetWindowPos(self.over, Some(HWND_TOP), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
            }
        }
        self.oc = Some((c, q))
    }
    fn hide_over(&mut self) {
        if self.oc.take().is_some() {
            self.on_over = false;
            unsafe {
                let _ = ShowWindow(self.over, SW_HIDE);
            }
            if self.app.mem.focus == 0 && self.app.now().is_some_and(|t| t.web()) {
                self.page_keys = true;
                self.keys()
            }
        }
    }
    /// Things done every few seconds.
    fn chores(&mut self) {
        let now = Instant::now();
        if self.app.s.data.borrow().sleep {
            for (id, v) in &mut self.views {
                if *id == self.shown || v.asleep || now - v.seen < Duration::from_secs(300) {
                    continue;
                }
                if self.app.tabs.iter().any(|t| t.id == *id && (t.audio || t.load)) {
                    continue;
                }
                if let Some(w) = v.web.as_ref().and_then(|w| w.cast::<ICoreWebView2_3>().ok()) {
                    unsafe {
                        if let Ok(w) = w.cast::<ICoreWebView2_19>() {
                            let _ = w.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
                        }
                        let _ = w.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))));
                    }
                    v.asleep = true
                }
            }
        }
        self.app.rest();
        let (l, lite) = shell_look().map_or((None, false), |l| (Some(l.0), l.1));
        if l != self.app.shell || lite != self.app.shell_lite {
            self.app.shell = l;
            self.app.shell_lite = lite;
            self.dirty = true
        }
        let d = is_default();
        if d != self.app.is_default {
            self.app.is_default = d;
            self.dirty = true
        }
    }
    fn mouse(&mut self, l: LPARAM, over: bool, screen: bool) {
        let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
        unsafe {
            if over {
                let _ = ClientToScreen(self.over, &mut p);
            }
            if over || screen {
                let _ = ScreenToClient(self.hwnd, &mut p);
            }
        }
        self.i.mouse = (p.x as f32 / self.app.scale, p.y as f32 / self.app.scale);
        self.i.inside = true;
        self.on_over = over;
        self.dirty = true
    }
}
fn clear(w: &ICoreWebView2) {
    unsafe {
        if let Ok(p) = w.cast::<ICoreWebView2_13>().and_then(|w| w.Profile()).and_then(|p| p.cast::<ICoreWebView2Profile2>()) {
            let _ = p.ClearBrowsingDataAll(&ClearBrowsingDataCompletedHandler::create(Box::new(|_| Ok(()))));
        }
    }
}
// a folder given with `--extension=`
thread_local! { static EXTRA: RefCell<Option<String>> = const { RefCell::new(None) }; }
thread_local! { static LATER: RefCell<Vec<(String, bool)>> = Default::default(); }
fn open_later(url: String, private: bool) {
    LATER.with(|l| l.borrow_mut().push((url, private)))
}

fn new_window(store: &Rc<Store>, urls: &[String], private: bool) -> windows::core::Result<()> {
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let place = store.data.borrow().place;
        let dpi = GetDpiForSystem() as i32;
        let n = WINS.with(|w| w.borrow().len()) as i32;
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW,
            CLASS,
            w!("Wayfarer"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1240 * dpi / 96,
            820 * dpi / 96,
            None,
            None,
            Some(inst),
            None,
        )?;
        let over = CreateWindowExW(WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, OVER, w!(""), WS_POPUP, 0, 0, 1, 1, Some(hwnd), None, Some(inst), None)?;
        SetWindowLongPtrW(over, GWLP_USERDATA, hwnd.0 as isize);
        let _ = DwmExtendFrameIntoClientArea(hwnd, &MARGINS { cyTopHeight: 1, ..Default::default() });
        let mut app = App::new(store.clone(), private);
        app.scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.;
        app.dark = system_dark();
        if let Some((l, lite)) = shell_look() {
            app.shell = Some(l);
            app.shell_lite = lite
        }
        app.is_default = is_default();
        if let (Some(l), Some(r)) = (std::env::var_os("LOCALAPPDATA"), std::env::var_os("APPDATA")) {
            app.found = crate::bring::find(l.as_ref(), r.as_ref()).into_iter().map(|s| (s, String::new(), false)).collect()
        }
        let mut on = BOOL(1);
        let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0));
        app.calm = !on.as_bool();
        app.paste = Rc::new(clip_get);
        for (i, u) in urls.iter().enumerate() {
            if i + 1 == urls.len() {
                app.open(u, None, false);
            } else {
                // the others load when they are first looked at
                let id = app.open("", None, true);
                app.tab(id).unwrap().url = u.clone();
            }
        }
        if urls.is_empty() {
            app.open("", None, false);
        }
        let scale = app.scale;
        let now = Instant::now();
        let win = Win {
            hwnd, over, app, c: Canvas::lean(8, 8, scale), oc: None, i: Input::default(), on_over: false, views: HashMap::new(), shown: 0, page_keys: !urls.is_empty(), dirty: true, last: now, high: 0, place: None, exts: vec![], tracking: false, clear: false, born: now, shots: vec![], lost: None, refocus: false,
        };
        win.frame_color();
        WINS.with(|w| w.borrow_mut().insert(hwnd.0 as isize, Rc::new(RefCell::new(win))));
        let _ = SetWindowPos(hwnd, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER);
        let mut show = SW_SHOWNORMAL;
        if let Some((x, y, w, h, max)) = place {
            let r = RECT { left: x, top: y, right: x + w, bottom: y + h };
            // only if a screen is still there
            if !MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() {
                let o = 28 * n * dpi / 96;
                let _ = SetWindowPos(hwnd, None, x + o, y + o, w, h, SWP_NOZORDER);
                if max && n == 0 {
                    show = SW_MAXIMIZE
                }
            }
        }
        let _ = ShowWindow(hwnd, show);
        let _ = SetForegroundWindow(hwnd);
        // the engine takes a moment to start; begin while the first page is being chosen
        make_env();
    }
    Ok(())
}
/// Whether `o` is a window belonging to `h`.
fn ours(h: HWND, o: HWND) -> bool {
    unsafe { !o.is_invalid() && o != h && GetAncestor(o, GA_ROOTOWNER) == h }
}
fn win(h: HWND) -> Option<Rc<RefCell<Win>>> {
    WINS.with(|w| w.borrow().get(&(h.0 as isize)).cloned())
}
extern "system" fn over_proc(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let main = HWND(GetWindowLongPtrW(h, GWLP_USERDATA) as *mut _);
        match m {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_SETCURSOR | WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_MOUSELEAVE => {
                if let Some(w) = win(main) {
                    if let Ok(mut w) = w.try_borrow_mut() {
                        return pointer(&mut w, m, l, true).unwrap_or_else(|| DefWindowProcW(h, m, wp, l));
                    }
                }
            }
            WM_MOUSEWHEEL => return SendMessageW(main, m, Some(wp), Some(l)),
            _ => {}
        }
        DefWindowProcW(h, m, wp, l)
    }
}
unsafe fn pointer(w: &mut Win, m: u32, l: LPARAM, over: bool) -> Option<LRESULT> {
    match m {
        WM_SETCURSOR => {
            if (l.0 & 0xffff) as u32 != HTCLIENT {
                return None;
            }
            let c = match w.app.cursor {
                Cursor::Arrow => IDC_ARROW,
                Cursor::Text => IDC_IBEAM,
                Cursor::Hand => IDC_HAND,
            };
            SetCursor(LoadCursorW(None, c).ok());
            return Some(LRESULT(1));
        }
        WM_MOUSELEAVE => {
            w.tracking = false;
            if over == w.on_over && !w.i.down {
                w.i.inside = false;
                w.on_over = false
            }
            w.dirty = true;
            return Some(LRESULT(0));
        }
        _ => {}
    }
    w.mouse(l, over, false);
    let from = if over { w.over } else { w.hwnd };
    if !w.tracking {
        w.tracking = true;
        let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: from, dwHoverTime: 0 });
    }
    match m {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            w.i.down = true;
            w.i.pressed = true;
            w.i.dbl = m == WM_LBUTTONDBLCLK;
            SetCapture(from);
            if !over && GetFocus() != w.hwnd {
                w.page_keys = false;
                let _ = SetFocus(Some(w.hwnd));
            }
            // each press is its own frame, so quick clicks aren't lost
            w.tick()
        }
        WM_LBUTTONUP => {
            w.i.down = false;
            w.i.released = true;
            let _ = ReleaseCapture();
            w.tick()
        }
        WM_RBUTTONDOWN => {
            w.i.right = true;
            w.tick()
        }
        WM_MBUTTONDOWN => {
            w.i.middle = true;
            w.tick()
        }
        _ => {}
    }
    Some(LRESULT(0))
}
fn key(w: &mut Win, vk: u32) -> bool {
    if VIRTUAL_KEY(vk as u16) == VK_ESCAPE {
        if w.app.full && w.app.pop.is_none() {
            w.full(false)
        } else {
            w.app.run(Cmd::Esc)
        }
        w.dirty = true;
        return true;
    }
    let typing = w.app.mem.focus != 0;
    let ctrl = held(VK_CONTROL) && !held(VK_MENU);
    let k = match VIRTUAL_KEY(vk as u16) {
        VK_UP => Some(Key::Up),
        VK_DOWN => Some(Key::Down),
        VK_LEFT if !held(VK_MENU) => Some(Key::Left),
        VK_RIGHT if !held(VK_MENU) => Some(Key::Right),
        VK_RETURN => Some(Key::Enter),
        VK_BACK => Some(Key::Back),
        VK_DELETE => Some(Key::Del),
        VK_HOME => Some(Key::Home),
        VK_END => Some(Key::End),
        VK_TAB if !ctrl => Some(Key::Tab),
        VK_A | VK_C | VK_V | VK_X if ctrl && typing && !held(VK_SHIFT) => Some(Key::Cmd((vk as u8 as char).to_ascii_lowercase())),
        _ => None,
    };
    if let Some(k) = k {
        w.i.keys.push(k);
        w.tick();
        return true;
    }
    if let Some(c) = command(vk) {
        w.app.run(c);
        w.dirty = true;
        return true;
    }
    false
}
extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let Some(rc) = win(h) else { return DefWindowProcW(h, m, wp, l) };
        let def = || DefWindowProcW(h, m, wp, l);
        // while a message is being answered, whatever it sets off is left to Windows
        macro_rules! w {
            () => {
                match rc.try_borrow_mut() {
                    Ok(w) => w,
                    Err(_) => return def(),
                }
            };
        }
        match m {
            NEWS => return LRESULT(0),
            WM_NCCALCSIZE if wp.0 != 0 => {
                // no title bar; the resize borders at the sides stay
                let full = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_THICKFRAME.0 == 0;
                if full {
                    return LRESULT(0);
                }
                let p = &mut *(l.0 as *mut NCCALCSIZE_PARAMS);
                let top = p.rgrc[0].top;
                let r = def();
                p.rgrc[0].top = top;
                if IsZoomed(h).as_bool() {
                    let d = GetDpiForWindow(h);
                    p.rgrc[0].top += GetSystemMetricsForDpi(SM_CYFRAME, d) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d)
                }
                return r;
            }
            WM_NCHITTEST => {
                let r = def();
                if r.0 != HTCLIENT as isize {
                    return r;
                }
                let w = w!();
                let mut p = POINT { x: l.0 as i16 as i32, y: (l.0 >> 16) as i16 as i32 };
                let _ = ScreenToClient(h, &mut p);
                let at = (p.x as f32 / w.app.scale, p.y as f32 / w.app.scale);
                if !w.app.full && !IsZoomed(h).as_bool() && at.1 < 5. {
                    return LRESULT(if at.0 < 10. { HTTOPLEFT } else if at.0 > w.app.w - 10. { HTTOPRIGHT } else { HTTOP } as isize);
                }
                if !w.app.full && w.app.max_at.has(at) {
                    return LRESULT(HTMAXBUTTON as isize);
                }
                return LRESULT(if w.app.caption(at) { HTCAPTION } else { HTCLIENT } as isize);
            }
            // over the zoom button Windows sends these instead, so its layouts can pop up there
            WM_NCMOUSEMOVE | WM_NCLBUTTONDOWN | WM_NCLBUTTONUP | WM_NCLBUTTONDBLCLK if wp.0 as u32 == HTMAXBUTTON => {
                let mut w = w!();
                w.mouse(l, false, true);
                if m == WM_NCMOUSEMOVE {
                    let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: h, dwHoverTime: 0 });
                } else {
                    let up = m == WM_NCLBUTTONUP;
                    w.i.down = !up;
                    w.i.pressed = !up;
                    w.i.released = up;
                    w.tick()
                }
                return LRESULT(0);
            }
            WM_NCMOUSELEAVE => {
                let mut w = w!();
                w.i.inside = false;
                w.dirty = true
            }
            WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN => {
                let mut w = w!();
                w.app.page_focus();
                w.dirty = true;
                w.tick();
                drop(w);
                return def();
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_MOUSELEAVE | WM_SETCURSOR => {
                let mut w = w!();
                if let Some(r) = pointer(&mut w, m, l, false) {
                    return r;
                }
                drop(w);
                return def();
            }
            WM_XBUTTONUP => {
                let mut w = w!();
                w.app.run(if (wp.0 >> 16) & 0xffff == 1 { Cmd::Back } else { Cmd::Forward });
                w.dirty = true;
                return LRESULT(1);
            }
            WM_MOUSEWHEEL => {
                let mut w = w!();
                w.i.wheel += (wp.0 >> 16) as i16 as f32 / 120. * 96.;
                w.dirty = true;
                return LRESULT(0);
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                let mut w = w!();
                let alt = m == WM_SYSKEYDOWN;
                if (!alt || held(VK_MENU) && wp.0 as u16 != VK_F4.0) && key(&mut w, wp.0 as u32) {
                    return LRESULT(0);
                }
                drop(w);
                return def();
            }
            WM_SYSCHAR => return if wp.0 == 32 { def() } else { LRESULT(0) },
            WM_CHAR => {
                let mut w = w!();
                let c = wp.0 as u16;
                let s = if (0xd800..0xdc00).contains(&c) {
                    w.high = c;
                    return LRESULT(0);
                } else if (0xdc00..0xe000).contains(&c) {
                    String::from_utf16_lossy(&[w.high, c])
                } else {
                    String::from_utf16_lossy(&[c])
                };
                if c >= 32 && c != 127 {
                    w.i.text.push_str(&s);
                    w.tick()
                }
                return LRESULT(0);
            }
            WM_ACTIVATE => {
                let mut w = w!();
                // the find bar and other small windows of the page count as this one
                let on = wp.0 & 0xffff != 0 || ours(h, HWND(l.0 as *mut _));
                w.lost = (wp.0 & 0xffff == 0).then(Instant::now);
                w.app.active = on;
                if !on {
                    w.app.deactivated()
                }
                w.dirty = true;
                drop(w);
                return def();
            }
            WM_SETFOCUS => {
                let mut w = w!();
                // not at once: Windows isn't finished moving it here
                w.refocus = w.page_keys && w.shown != 0 && w.app.pop.is_none() && !w.i.down;
                return LRESULT(0);
            }
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                BeginPaint(h, &mut p);
                let _ = EndPaint(h, &p);
                if let Ok(mut w) = rc.try_borrow_mut() {
                    if w.c.size().0 > 8 {
                        paint(h, |to| w.c.again(to))
                    }
                    w.dirty = true
                }
                return LRESULT(0);
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_SIZE | WM_MOVE => {
                if let Ok(mut w) = rc.try_borrow_mut() {
                    if m == WM_SIZE {
                        w.tick()
                    } else {
                        if w.app.pop.is_some() {
                            w.app.shut();
                            w.dirty = true
                        }
                        for v in w.views.values() {
                            if let Some(c) = &v.ctl {
                                let _ = c.NotifyParentWindowPositionChanged();
                            }
                        }
                    }
                }
            }
            WM_GETMINMAXINFO => {
                let p = &mut *(l.0 as *mut MINMAXINFO);
                let d = GetDpiForWindow(h).max(96) as i32;
                p.ptMinTrackSize = POINT { x: 520 * d / 96, y: 360 * d / 96 };
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                let r = *(l.0 as *const RECT);
                if let Ok(mut w) = rc.try_borrow_mut() {
                    w.app.scale = (wp.0 & 0xffff) as f32 / 96.;
                    w.dirty = true
                }
                let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                return LRESULT(0);
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED => {
                let mut w = w!();
                w.app.dark = system_dark();
                w.frame_color();
                w.dirty = true
            }
            WM_COPYDATA => {
                // another Wayfarer was started with an address
                let c = &*(l.0 as *const COPYDATASTRUCT);
                if c.dwData == 0x57 && c.cbData < 64_000 && !c.lpData.is_null() {
                    let s = String::from_utf8_lossy(std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize)).to_string();
                    if let Some(p) = s.strip_prefix("private:") {
                        open_later(p.into(), true)
                    } else {
                        let mut w = w!();
                        let u = start_address(&s);
                        w.app.open(&u, None, false);
                        w.dirty = true
                    }
                }
                return LRESULT(1);
            }
            WM_CLOSE => {
                let mut w = w!();
                let mut p = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(h, &mut p);
                if !w.app.private && !w.app.full {
                    let r = p.rcNormalPosition;
                    let mut d = w.app.s.data.borrow_mut();
                    d.place = Some((r.left, r.top, r.right - r.left, r.bottom - r.top, IsZoomed(h).as_bool()));
                    d.tabs = if d.reopen { w.app.tabs.iter().filter(|t| t.web()).map(|t| t.url.clone()).collect() } else { vec![] };
                    w.app.s.dirty.set(true)
                }
                let _ = ShowWindow(h, SW_HIDE);
                for (_, v) in w.views.drain() {
                    if let Some(c) = v.ctl {
                        let _ = c.Close();
                    }
                }
                let over = w.over;
                drop(w);
                WINS.with(|w| w.borrow_mut().remove(&(h.0 as isize)));
                let _ = DestroyWindow(over);
                let _ = DestroyWindow(h);
                if WINS.with(|w| w.borrow().is_empty()) {
                    QUIT.set(true);
                    PostQuitMessage(0)
                }
                return LRESULT(0);
            }
            _ => {}
        }
        def()
    }
}
/// An address from outside: only websites, never files or scripts.
fn start_address(s: &str) -> String {
    let s = s.trim().trim_matches('"');
    if s.is_empty() {
        return String::new();
    }
    let search = STORE.with(|d| d.borrow().as_ref().map_or(ENGINES[0].1.to_string(), |s| s.data.borrow().search.clone()));
    address(s, &search)
}
fn save(s: &Store, wait: bool) {
    let mut jobs = vec![];
    if s.dirty.take() {
        let d = s.data.borrow().clone();
        jobs.push(std::thread::spawn(move || store(&dir().join("wayfarer.json"), &d)))
    }
    if s.dirty_hist.take() {
        let h = s.hist.borrow().clone();
        jobs.push(std::thread::spawn(move || store(&dir().join("history.json"), &h)))
    }
    if wait {
        for j in jobs {
            let _ = j.join();
        }
    }
}

/// Runs the browser. `args` are addresses and `--private`.
pub fn main(args: Vec<String>) {
    let private = args.iter().any(|a| a == "--private");
    EXTRA.with(|x| *x.borrow_mut() = args.iter().find_map(|a| a.strip_prefix("--extension=").map(|s| s.to_string())));
    let urls: Vec<String> = args.into_iter().filter(|a| !a.starts_with("--")).collect();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // Simple Shell groups windows by this, and so does the taskbar
        let _ = SetCurrentProcessExplicitAppUserModelID(w!("gdnarrator-sketch.Wayfarer"));
        let name = HSTRING::from(format!("Local\\Wayfarer-{:x}", dir().to_string_lossy().bytes().fold(5381u32, |h, b| h.wrapping_mul(33) ^ b as u32)));
        let _one = CreateMutexW(None, true, &name);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            for _ in 0..40 {
                if let Ok(w) = FindWindowW(CLASS, None) {
                    let mut pid = 0;
                    GetWindowThreadProcessId(w, Some(&mut pid));
                    let _ = AllowSetForegroundWindow(pid);
                    let s = format!("{}{}", if private { "private:" } else { "" }, urls.first().map_or("", |u| u.as_str()));
                    let c = COPYDATASTRUCT { dwData: 0x57, cbData: s.len() as u32, lpData: s.as_ptr() as *mut _ };
                    SendMessageW(w, WM_COPYDATA, None, Some(LPARAM(&c as *const _ as isize)));
                    if IsIconic(w).as_bool() {
                        let _ = ShowWindow(w, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(w);
                    return;
                }
                std::thread::sleep(Duration::from_millis(100))
            }
        }
        let inst: HINSTANCE = GetModuleHandleW(None).unwrap().into();
        let icon = LoadIconW(Some(inst), PCWSTR(1 as *const u16)).unwrap_or_default();
        for (n, p) in [(CLASS, proc as WNDPROC_), (OVER, over_proc as WNDPROC_)] {
            RegisterClassExW(&WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_DBLCLKS,
                lpfnWndProc: Some(p),
                hInstance: inst,
                hIcon: icon,
                hIconSm: icon,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                lpszClassName: n,
                ..Default::default()
            });
        }
        let d: Data = load(&dir().join("wayfarer.json"));
        bits(&d);
        let last = if d.reopen && urls.is_empty() && !private { d.tabs.clone() } else { vec![] };
        let s = Store::new(d, load(&dir().join("history.json")));
        STORE.with(|x| *x.borrow_mut() = Some(s.clone()));
        let urls: Vec<String> = if urls.is_empty() { last } else { urls.iter().map(|u| start_address(u)).collect() };
        if let Err(e) = new_window(&s, &urls, private) {
            log(&format!("window: {e}"));
            return;
        }
        caretaker();
        run(&s);
        let wipe = s.data.borrow().wipe;
        if wipe {
            s.hist.borrow_mut().list.clear();
            s.data.borrow_mut().tabs.clear();
            s.dirty.set(true);
            s.dirty_hist.set(true)
        }
        save(&s, true);
        // pages finish what they were doing
        ENV.with(|e| *e.borrow_mut() = Env::None);
        if wipe {
            // the engine lets go of its files a moment after its last page
            let d = dir();
            for _ in 0..60 {
                let gone = ["Engine", "icons"].iter().all(|n| {
                    let p = d.join(n);
                    !p.exists() || std::fs::remove_dir_all(p).is_ok()
                });
                if gone {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250))
            }
        }
        CoUninitialize()
    }
}
type WNDPROC_ = unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT;
unsafe fn run(s: &Rc<Store>) {
    let mut m = MSG::default();
    let mut chore = Instant::now();
    let mut saved = Instant::now();
    loop {
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            if m.message == WM_QUIT {
                return;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
        // news from pages
        while let Some((h, e)) = NEWSQ.with(|q| q.borrow_mut().pop_front()) {
            let Some(w) = win(HWND(h as *mut _)) else { continue };
            if matches!(&e, Ev::ExtFail(s) if s == "\0pick") {
                if let Some(f) = pick_folder(HWND(h as *mut _)) {
                    w.borrow_mut().add_ext(f)
                }
            }
            w.borrow_mut().news(e);
        }
        *ALL.lock().unwrap() = wins();
        if let Some(t) = FRESH.lock().unwrap().take() {
            for h in wins() {
                if let Some(w) = win(HWND(h as *mut _)) {
                    let mut w = w.borrow_mut();
                    w.app.toast = Some((t.clone(), 6.));
                    w.app.fresh = t.clone();
                    w.dirty = true
                }
            }
        }
        for (h, i, r) in std::mem::take(&mut *HAULS.lock().unwrap()) {
            // the bookmarks belong to every window, so they are kept even if this one is gone
            let said = match r {
                Ok(x) => {
                    let (a, b) = crate::bring::merge(x, &mut s.data.borrow_mut(), &mut s.hist.borrow_mut());
                    s.dirty.set(true);
                    s.dirty_hist.set(true);
                    crate::bring::told(a, b)
                }
                Err(e) => e,
            };
            if let Some(w) = win(HWND(h as *mut _)) {
                let mut w = w.borrow_mut();
                if let Some(f) = w.app.found.get_mut(i) {
                    (f.1, f.2) = (said, false)
                }
                w.dirty = true
            }
        }
        for (u, p) in LATER.with(|l| std::mem::take(&mut *l.borrow_mut())) {
            let u = if u.is_empty() { vec![] } else { vec![start_address(&u)] };
            if let Err(e) = new_window(s, &u, p) {
                log(&format!("window: {e}"))
            }
        }
        let (mut moving, mut blink) = (false, false);
        let mut soon = Duration::from_secs(20);
        for h in wins() {
            let Some(w) = win(HWND(h as *mut _)) else { continue };
            let mut w = w.borrow_mut();
            let now = Instant::now();
            let due = w.shots.iter().any(|s| s.1 <= now);
            if due {
                let cur = w.shown;
                let mine = w.shots.iter().any(|s| s.1 <= now && s.0 == cur);
                w.shots.retain(|s| s.1 > now);
                if mine {
                    w.shoot()
                }
            }
            if let Some(t) = w.shots.iter().map(|s| s.1).min() {
                soon = soon.min(t.saturating_duration_since(now))
            }
            if std::mem::take(&mut w.refocus) {
                w.keys()
            }
            if trace() {
                thread_local! { static LAST: RefCell<String> = Default::default(); }
                let mut g = GUITHREADINFO { cbSize: std::mem::size_of::<GUITHREADINFO>() as u32, ..Default::default() };
                let _ = GetGUIThreadInfo(0, &mut g);
                let name = |h: HWND| {
                    let mut b = [0u16; 64];
                    let n = GetClassNameW(h, &mut b) as usize;
                    format!("{:?} {} visible {}", h.0, String::from_utf16_lossy(&b[..n]), IsWindowVisible(h).as_bool())
                };
                let f = GetForegroundWindow();
                let s = format!("front {} ours {} focus {}", name(f), f == w.hwnd || ours(w.hwnd, f), name(g.hwndFocus));
                if LAST.with(|l| std::mem::replace(&mut *l.borrow_mut(), s.clone())) != s {
                    log(&s)
                }
                soon = soon.min(Duration::from_millis(100))
            }
            // when a page's own window closes, nobody may be left in front; take the keyboard back
            if let Some(t) = w.lost {
                let f = GetForegroundWindow();
                if f == w.hwnd {
                    w.lost = None
                } else if f.is_invalid() || ours(w.hwnd, f) && !IsWindowVisible(f).as_bool() {
                    w.lost = None;
                    let _ = SetForegroundWindow(w.hwnd);
                    w.page_keys = true;
                    w.keys()
                } else if ours(w.hwnd, f) || t.elapsed() < Duration::from_secs(1) {
                    soon = soon.min(Duration::from_millis(150))
                }
            }
            // once, a few seconds in: there is a desktop to go with this
            let ask = !w.app.private && w.app.shell.is_none() && w.app.pop.is_none() && !w.app.s.data.borrow().asked_shell;
            if ask {
                let t = Duration::from_secs(4).saturating_sub(w.born.elapsed());
                if t.is_zero() && w.app.active {
                    w.app.s.data.borrow_mut().asked_shell = true;
                    w.app.s.dirty.set(true);
                    w.app.pop = Some(Pop::Ask(Ask::Shell));
                    w.app.stale = true;
                    w.dirty = true
                } else {
                    soon = soon.min(t.max(Duration::from_millis(300)))
                }
            }
            if w.dirty || w.app.anim || w.app.mem.blink {
                w.tick()
            }
            moving |= w.dirty || w.app.anim;
            blink |= w.app.mem.blink;
        }
        if chore.elapsed() > Duration::from_secs(20) {
            chore = Instant::now();
            for h in wins() {
                if let Some(w) = win(HWND(h as *mut _)) {
                    w.borrow_mut().chores()
                }
            }
        }
        if (s.dirty.get() || s.dirty_hist.get()) && saved.elapsed() > Duration::from_secs(3) {
            saved = Instant::now();
            save(s, false)
        }
        if moving {
            // one frame per screen refresh
            if DwmFlush().is_err() {
                std::thread::sleep(Duration::from_millis(8))
            }
            continue;
        }
        if s.dirty.get() || s.dirty_hist.get() {
            soon = soon.min(Duration::from_secs(3))
        }
        if blink {
            soon = soon.min(Duration::from_millis(265))
        }
        if NEWSQ.with(|q| q.borrow().is_empty()) && LATER.with(|l| l.borrow().is_empty()) {
            MsgWaitForMultipleObjectsEx(None, soon.as_millis() as u32, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
    }
}
