//! Windows. What is on the screen comes from UI Automation, on a thread of its own: a program that does not answer costs
//! a moment, not the work. Whose a window is, its topmost window's process says: DuoWave's panel is drawn by WebView2's
//! processes inside DuoWave's own window. A program is known by its file's name in small letters, a Store program by its
//! own id. Programs are found and started by the shell's folder of them, the one the Start menu shows.

use std::collections::HashMap;
use std::sync::{mpsc, LazyLock, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use windows::core::{w, Interface, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, E_ACCESSDENIED, HWND, LPARAM, POINT, PROPERTYKEY, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Storage::EnhancedStorage::{
    PKEY_FileDescription, PKEY_Link_Arguments, PKEY_Link_TargetParsingPath,
};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    COINIT_DISABLE_OLE1DDE, COINIT_MULTITHREADED,
};
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Accessibility::{
    CUIAutomation, CUIAutomation8, IUIAutomation, IUIAutomation2, IUIAutomationCacheRequest, IUIAutomationElement,
    IUIAutomationTreeWalker, UIA_ButtonControlTypeId, UIA_CheckBoxControlTypeId, UIA_ComboBoxControlTypeId,
    UIA_ControlTypePropertyId, UIA_DataItemControlTypeId, UIA_DocumentControlTypeId, UIA_EditControlTypeId,
    UIA_HelpTextPropertyId, UIA_HyperlinkControlTypeId, UIA_ListControlTypeId, UIA_ListItemControlTypeId,
    UIA_MenuItemControlTypeId, UIA_NamePropertyId, UIA_PaneControlTypeId, UIA_RadioButtonControlTypeId,
    UIA_SplitButtonControlTypeId, UIA_TabItemControlTypeId, UIA_TextControlTypeId, UIA_TreeControlTypeId,
    UIA_TreeItemControlTypeId, UIA_CONTROLTYPE_ID,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MOUSEEVENTF_WHEEL, MOUSEINPUT, VIRTUAL_KEY,
};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, SHCreateItemFromParsingName,
    SHGetKnownFolderItem, ShellExecuteExW, KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
    SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, GetAncestor, GetClassNameW, GetDlgItem, GetForegroundWindow, GetWindow,
    GetWindowLongPtrW, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW,
    RegisterWindowMessageW, SendMessageTimeoutW, SetForegroundWindow, ShowWindowAsync, WindowFromPoint, DM_GETDEFID,
    GA_ROOT, GWL_EXSTYLE, GW_OWNER, SMTO_ABORTIFHUNG, SW_RESTORE, SW_SHOWNORMAL, WM_GETTEXT, WS_EX_TOOLWINDOW,
};

use crate::keys::Chord;
use crate::names::{pick, runs, Entry, Shelf};
use crate::reader::Reader;
use crate::{in_program, Element, Program, Starter, OWN, WAIT};

/// How long UI Automation itself waits for a program at each question: less than `WAIT`, so that one that hangs does not
/// hold up the next press for long.
const UIA_TIMEOUT_MS: u32 = 250;
/// How many elements up a press on a label looks for its button.
const PARENTS: usize = 3;
/// How long a browser is given to tell its page apart after the first question about it.
const WAKE: Duration = Duration::from_millis(100);
/// What is at a point of a page whose browser has not told it apart yet.
const WHOLE_PAGE: [&str; 2] = ["Document", "Pane"];
/// How long a dialog may take to name its default button.
const DIALOG_WAIT_MS: u32 = 50;
/// How long the shell may take: the folder of programs has hundreds of them.
const SHELL_WAIT: Duration = Duration::from_secs(10);
const NAME_WAIT: Duration = Duration::from_secs(1);
/// How long a start is waited for.
const START_WAIT: Duration = Duration::from_secs(10);
/// How long a started program's window is waited for, and how often it is looked for.
const WINDOW_WAIT: Duration = Duration::from_secs(8);
const POLL: Duration = Duration::from_millis(150);
/// How long a window may take to come in front.
const FORWARD_WAIT: Duration = Duration::from_secs(1);
const FORWARD_POLL: Duration = Duration::from_millis(40);
/// How long the modifiers stay down after the key: a program reads them with it.
const CHORD_HOLD: Duration = Duration::from_millis(30);
/// A virtual key no program has a use for.
const NO_KEY: u16 = 0xE8;
/// One notch of a wheel.
const NOTCH: i32 = 120;
/// What `DM_GETDEFID` answers with in its upper half when the dialog has a default button.
const HAS_DEFAULT: usize = 0x534B;
/// Windows 10 2004, the first where a window can be left out of every capture.
const HIDES_FROM_CAPTURE: u32 = 19041;

/// The words the guard knows (touch/guard.rs); anything else is told by its number.
const ROLES: [(UIA_CONTROLTYPE_ID, &str); 17] = [
    (UIA_ButtonControlTypeId, "Button"),
    (UIA_CheckBoxControlTypeId, "CheckBox"),
    (UIA_ComboBoxControlTypeId, "ComboBox"),
    (UIA_DataItemControlTypeId, "DataItem"),
    (UIA_DocumentControlTypeId, "Document"),
    (UIA_EditControlTypeId, "Edit"),
    (UIA_HyperlinkControlTypeId, "Hyperlink"),
    (UIA_ListControlTypeId, "List"),
    (UIA_ListItemControlTypeId, "ListItem"),
    (UIA_MenuItemControlTypeId, "MenuItem"),
    (UIA_PaneControlTypeId, "Pane"),
    (UIA_RadioButtonControlTypeId, "RadioButton"),
    (UIA_SplitButtonControlTypeId, "SplitButton"),
    (UIA_TabItemControlTypeId, "TabItem"),
    (UIA_TextControlTypeId, "Text"),
    (UIA_TreeControlTypeId, "Tree"),
    (UIA_TreeItemControlTypeId, "TreeItem"),
];

static AUTOMATION: Reader<Option<Automation>> = Reader::new("screen-uia", Automation::start);
static SHELL: Reader<Shelf> = Reader::new("screen-shell", shell);
/// The programs' names by their ids: the shell is slow to tell them.
static NAMES: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

pub(crate) fn element_at(x: i32, y: i32, pressed: fn(&str) -> bool) -> Option<Element> {
    let point = POINT { x, y };
    // SAFETY: a plain lookup.
    let window = top_of(unsafe { WindowFromPoint(point) });
    let owner = Owner::of(window);
    let (window, until) = (window.0 as isize, Instant::now() + WAIT);
    let read = AUTOMATION.ask(WAIT, move |ui| ui.as_mut()?.at(point, window, pressed, until)).flatten();
    in_program(read, owner.map(|owner| owner.id))
}

pub(crate) fn focused(pressed: fn(&str) -> bool) -> Option<Element> {
    // SAFETY: no arguments.
    let window = unsafe { GetForegroundWindow() };
    let read = AUTOMATION.ask(WAIT, |ui| ui.as_ref()?.focused()).flatten();
    let mut element = in_program(read, Owner::of(window).map(|owner| owner.id))?;
    if !pressed(&element.role) {
        element.default_button = default_button(window);
    }
    Some(element)
}

pub(crate) fn front() -> Option<Program> {
    // SAFETY: no arguments.
    Owner::of(unsafe { GetForegroundWindow() }).map(Owner::program)
}

/// Without its name, for which the shell is asked.
pub(crate) fn front_id() -> Option<String> {
    // SAFETY: no arguments.
    Owner::of(unsafe { GetForegroundWindow() }).map(|owner| owner.id)
}

pub(crate) fn find(name: &str) -> Option<Program> {
    let name = name.to_owned();
    let entry = SHELL.ask(SHELL_WAIT, move |shelf| shelf.get(|entries| pick(entries, &name))).flatten()?;
    Some(Program { name: entry.name().into(), id: entry.id })
}

pub(crate) fn open(program: &Program, _starter: Starter) -> Result<(), String> {
    if bring_forward(&program.id) {
        return Ok(());
    }
    // SAFETY: no arguments.
    let before = unsafe { GetForegroundWindow() };
    let wanted = program.clone();
    let place = SHELL.ask(SHELL_WAIT, move |shelf| place_of(shelf, &wanted)).ok_or("the shell does not answer")?;
    start(place.ok_or("it is not in the Start menu")?)?;
    // A program started by one that is not in front may open behind the others.
    let until = Instant::now() + WINDOW_WAIT;
    while Instant::now() < until {
        thread::sleep(POLL);
        // SAFETY: no arguments.
        let now = unsafe { GetForegroundWindow() };
        if bring_forward(&program.id) || (now != before && !now.is_invalid()) {
            break;
        }
    }
    wake();
    Ok(())
}

pub(crate) fn press_keys(chord: &Chord) -> Result<(), String> {
    let mut events: Vec<INPUT> = chord.modifiers.iter().map(|key| key_event(key.virtual_key, false)).collect();
    events.extend([key_event(chord.key.virtual_key, false), key_event(chord.key.virtual_key, true)]);
    let pressed = send(&events);
    if chord.modifiers.is_empty() {
        return pressed;
    }
    thread::sleep(CHORD_HOLD);
    let released: Vec<INPUT> = chord.modifiers.iter().rev().map(|key| key_event(key.virtual_key, true)).collect();
    pressed.and(send(&released))
}

pub(crate) fn scroll(notches: i32) -> Result<(), String> {
    let mi = MOUSEINPUT {
        // A wheel turned towards the person is negative.
        mouseData: notches.saturating_mul(-NOTCH).cast_unsigned(),
        dwFlags: MOUSEEVENTF_WHEEL,
        ..Default::default()
    };
    send(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }])
}

/// A window with more rights than ours takes no keys and no clicks from us (User Interface Privilege Isolation), and
/// only a message to it says so: one that no program knows is sent to find it out.
pub(crate) fn out_of_reach(at: Option<(i32, i32)>) -> bool {
    // SAFETY: plain lookups, and a message that carries nothing.
    unsafe {
        let window = match at {
            Some((x, y)) => WindowFromPoint(POINT { x, y }),
            None => GetForegroundWindow(),
        };
        let knock = RegisterWindowMessageW(w!("DuoWaveKnock"));
        !window.is_invalid()
            && knock != 0
            && PostMessageW(Some(window), knock, WPARAM(0), LPARAM(0))
                .is_err_and(|error| error.code() == E_ACCESSDENIED)
    }
}

pub(crate) fn see_through() -> bool {
    true
}

pub(crate) fn wayland() -> bool {
    false
}

pub(crate) fn can_hide_from_capture() -> bool {
    static BUILD: LazyLock<u32> = LazyLock::new(|| {
        let size = u32::try_from(size_of::<OSVERSIONINFOW>()).unwrap_or(0);
        let mut version = OSVERSIONINFOW { dwOSVersionInfoSize: size, ..Default::default() };
        // SAFETY: a local with its size. Unlike GetVersionEx it tells the true version to a program without a manifest.
        let _ = unsafe { RtlGetVersion(&raw mut version) };
        version.dwBuildNumber
    });
    *BUILD >= HIDES_FROM_CAPTURE
}

/// UI Automation starts slowly: before the first press, not during it.
pub(crate) fn watch(on: bool) {
    if on {
        AUTOMATION.tell(|ui| {
            if let Some(ui) = ui {
                ui.woken.clear();
            }
        });
        wake();
    }
}

/// One question to the program in front. A browser tells a page apart only from the first question about it on.
fn wake() {
    AUTOMATION.tell(|ui| {
        let _ = ui.as_ref().and_then(Automation::focused);
    });
}

pub(crate) fn leave() {}

// --- The elements ----------------------------------------------------------------------------------------------------

struct Automation {
    ui: IUIAutomation,
    walker: IUIAutomationTreeWalker,
    /// What is read of an element, in one question to its program.
    wanted: IUIAutomationCacheRequest,
    /// The windows whose page was asked about already in this work.
    woken: Vec<isize>,
}

impl Automation {
    /// On its own thread, in the multithreaded apartment: the app's own threads may be in a single-threaded one, where a
    /// question about the app's own window would wait for itself.
    fn start() -> Option<Automation> {
        // SAFETY: this thread's apartment, entered once and kept for its life; the class ids are UI Automation's, and the
        // rest are plain calls of the objects it gives.
        let started = || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let ui = CoCreateInstance::<_, IUIAutomation>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                .or_else(|_| CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER))?;
            if let Ok(timed) = ui.cast::<IUIAutomation2>() {
                let _ = timed.SetConnectionTimeout(UIA_TIMEOUT_MS);
                let _ = timed.SetTransactionTimeout(UIA_TIMEOUT_MS);
            }
            let wanted = ui.CreateCacheRequest()?;
            for property in [UIA_ControlTypePropertyId, UIA_NamePropertyId, UIA_HelpTextPropertyId] {
                wanted.AddProperty(property)?;
            }
            Ok(Automation { walker: ui.ControlViewWalker()?, ui, wanted, woken: Vec::new() })
        };
        started()
            .map_err(|error: windows::core::Error| {
                tracing::warn!(target: "screen", "UI Automation is not there: {error}");
            })
            .ok()
    }

    /// What is at the point of the window, as `look` finds it; looked at twice when only the page as a whole is there and
    /// its browser was not asked about it before.
    fn at(&mut self, point: POINT, window: isize, pressed: fn(&str) -> bool, until: Instant) -> Option<Element> {
        let found = self.look(point, pressed, until)?;
        if !WHOLE_PAGE.contains(&found.role.as_str()) || self.woken.contains(&window) {
            return Some(found);
        }
        self.woken.push(window);
        if Instant::now() + WAKE >= until {
            return Some(found);
        }
        thread::sleep(WAKE);
        self.look(point, pressed, until).or(Some(found))
    }

    /// The element at the point, or the button it is a part of; no further up when the time is over.
    fn look(&self, point: POINT, pressed: fn(&str) -> bool, until: Instant) -> Option<Element> {
        // SAFETY: COM calls in this thread's apartment; the windows crate releases each object it returns.
        let mut element = unsafe { self.ui.ElementFromPointBuildCache(point, &self.wanted) }.ok()?;
        let own = read(&element);
        for _ in 0..PARENTS {
            if pressed(&own.role) || Instant::now() >= until {
                break;
            }
            // SAFETY: as above.
            let around = unsafe { self.walker.GetParentElementBuildCache(&element, &self.wanted) };
            let Ok(around) = around else { break };
            let read = read(&around);
            if pressed(&read.role) {
                // A button without a name of its own is called by the words on it.
                let name = if read.name.is_empty() { own.name } else { read.name };
                return Some(Element { name, ..read });
            }
            element = around;
        }
        Some(own)
    }

    fn focused(&self) -> Option<Element> {
        // SAFETY: as in `look`.
        unsafe { self.ui.GetFocusedElementBuildCache(&self.wanted) }.ok().map(|element| read(&element))
    }
}

/// What an element is and what a person reads on it; its hint when it has no words (a button that is a picture).
fn read(element: &IUIAutomationElement) -> Element {
    // SAFETY: what came with the element is read, its program is not asked again.
    let (control, name) = unsafe { (element.CachedControlType(), element.CachedName()) };
    let control = control.unwrap_or_default();
    let role = ROLES.iter().find(|(known, _)| *known == control);
    let mut name = name.map(|name| name.to_string()).unwrap_or_default();
    if name.trim().is_empty() {
        // SAFETY: as above.
        name = unsafe { element.CachedHelpText() }.map(|hint| hint.to_string()).unwrap_or_default();
    }
    Element {
        role: role.map_or_else(|| format!("control {}", control.0), |(_, role)| (*role).into()),
        name: name.trim().into(),
        ..Element::default()
    }
}

/// The button a Return presses in the system's own kind of dialog, whatever has the keys in it.
fn default_button(window: HWND) -> Option<String> {
    if class_of(window) != "#32770" {
        return None;
    }
    let answer = ask_window(window, DM_GETDEFID, 0, 0)?;
    if (answer >> 16) & 0xFFFF != HAS_DEFAULT {
        return None;
    }
    // SAFETY: only looks the button up.
    let button = unsafe { GetDlgItem(Some(window), i32::try_from(answer & 0xFFFF).ok()?) }.ok()?;
    let mut words = [0u16; 256];
    ask_window(button, WM_GETTEXT, words.len(), words.as_mut_ptr() as isize)?;
    // «&» stands before the letter that presses it.
    let name = wide(&words).replace('&', "");
    (!name.trim().is_empty()).then(|| name.trim().into())
}

/// A message's answer, when the window gives one in time.
fn ask_window(window: HWND, message: u32, wparam: usize, lparam: isize) -> Option<usize> {
    let mut answer = 0usize;
    // SAFETY: the messages asked only read; a buffer in `lparam` is the caller's and lives until this returns, as Windows
    // copies the answer into it before that.
    let sent = unsafe {
        SendMessageTimeoutW(
            window,
            message,
            WPARAM(wparam),
            LPARAM(lparam),
            SMTO_ABORTIFHUNG,
            DIALOG_WAIT_MS,
            Some(&raw mut answer),
        )
    };
    (sent.0 != 0).then_some(answer)
}

fn class_of(window: HWND) -> String {
    let mut name = [0u16; 128];
    // SAFETY: the buffer is a local with its length, and holds zeros after the text.
    unsafe { GetClassNameW(window, &mut name) };
    wide(&name)
}

// --- Whose a window is -----------------------------------------------------------------------------------------------

/// The program a window is of: its id, and the file it runs from.
struct Owner {
    id: String,
    path: String,
}

impl Owner {
    fn of(window: HWND) -> Option<Owner> {
        let top = top_of(window);
        if top.is_invalid() {
            return None;
        }
        let process = process_of(top)?;
        // SAFETY: no arguments.
        if process == unsafe { GetCurrentProcessId() } {
            return Some(Owner { id: OWN.into(), path: String::new() });
        }
        let owner = Owner::of_process(process)?;
        if owner.id != "applicationframehost.exe" {
            return Some(owner);
        }
        // A Store program's window stands inside a frame of the system's.
        // SAFETY: only looks the window up.
        let inside = unsafe { FindWindowExW(Some(top), None, w!("Windows.UI.Core.CoreWindow"), PCWSTR::null()) };
        inside.ok().and_then(process_of).and_then(Owner::of_process).or(Some(owner))
    }

    /// None for a process whose rights are above ours: it does not say what it runs.
    fn of_process(process: u32) -> Option<Owner> {
        let mut path = vec![0u16; 1024];
        let mut path_length = u32::try_from(path.len()).ok()?;
        let mut store = [0u16; 256];
        let mut store_length = u32::try_from(store.len()).ok()?;
        // SAFETY: the handle is closed below; the buffers are locals given with their lengths, and hold zeros after the
        // text.
        let (read, packaged) = unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
            let path = PWSTR(path.as_mut_ptr());
            let read = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, path, &raw mut path_length);
            let packaged = GetApplicationUserModelId(handle, &raw mut store_length, Some(PWSTR(store.as_mut_ptr())));
            let _ = CloseHandle(handle);
            (read.is_ok(), packaged == ERROR_SUCCESS)
        };
        if !read {
            return None;
        }
        let path = wide(&path);
        let id = if packaged { wide(&store) } else { file_of(&path).to_lowercase() };
        Some(Owner { id, path })
    }

    fn program(self) -> Program {
        if self.id == OWN {
            return Program::own();
        }
        let known = lock(&NAMES).get_or_insert_default().get(&self.id).cloned();
        let name = known.unwrap_or_else(|| {
            let (id, path) = (self.id.clone(), self.path.clone());
            let told = SHELL.ask(NAME_WAIT, move |_| name_of(&id, &path)).flatten();
            match told {
                Some(name) => {
                    lock(&NAMES).get_or_insert_default().insert(self.id.clone(), name.clone());
                    name
                }
                None => stem(file_of(&self.path)).into(),
            }
        });
        Program { id: self.id, name }
    }
}

/// The whole window this one is a part of: itself when it has none above it.
fn top_of(window: HWND) -> HWND {
    // SAFETY: a plain lookup.
    let top = unsafe { GetAncestor(window, GA_ROOT) };
    if top.is_invalid() {
        window
    } else {
        top
    }
}

pub(crate) fn process_of(window: HWND) -> Option<u32> {
    let mut process = 0u32;
    // SAFETY: only looks the window up; `process` is a local.
    unsafe { GetWindowThreadProcessId(window, Some(&raw mut process)) };
    (process != 0).then_some(process)
}

/// `chrome.exe` of its path.
fn file_of(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

fn stem(file: &str) -> &str {
    file.rsplit_once('.').map_or(file, |(stem, _)| stem)
}

/// The text of a buffer up to its zero.
fn wide(buffer: &[u16]) -> String {
    String::from_utf16_lossy(buffer.split(|unit| *unit == 0).next().unwrap_or_default())
}

// --- Bringing forward ------------------------------------------------------------------------------------------------

/// Puts the program's topmost window in front; false when it has none, or Windows does not let it.
fn bring_forward(id: &str) -> bool {
    let of_it = |window: HWND| Owner::of(window).is_some_and(|owner| owner.id == id);
    // SAFETY: no arguments.
    let front = unsafe { GetForegroundWindow() };
    if !of_the_desktop(front) && of_it(front) {
        return true;
    }
    let Some(window) = windows().into_iter().find(|window| of_it(*window)) else { return false };
    // SAFETY: another program's window, named by its handle: asked to show itself, then put in front.
    let forward = unsafe {
        if IsIconic(window).as_bool() {
            // Not waited for in the call: a program that hangs would never answer it.
            let _ = ShowWindowAsync(window, SW_RESTORE);
        }
        // Windows lets a program change what is in front only when the last key or click was its own: a key nobody uses.
        // Not a move of the mouse: Dexter's client takes one that is not its own for the person's.
        let _ = send(&[key_event(NO_KEY, false), key_event(NO_KEY, true)]);
        SetForegroundWindow(window).as_bool()
    };
    let until = Instant::now() + FORWARD_WAIT;
    // SAFETY: plain questions about a window.
    while forward && unsafe { IsIconic(window).as_bool() || GetForegroundWindow() != window } && Instant::now() < until
    {
        thread::sleep(FORWARD_POLL);
    }
    forward
}

/// The desktop itself and the taskbar: windows of File Explorer's process that are none of its folders.
fn of_the_desktop(window: HWND) -> bool {
    ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&class_of(window).as_str())
}

/// The windows a person can switch to, the front one first.
fn windows() -> Vec<HWND> {
    unsafe extern "system" fn add(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: the list given below, alive while the windows are gone over.
        unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
        BOOL(1)
    }
    let mut list: Vec<HWND> = Vec::new();
    // SAFETY: `add` runs on this thread before the call returns.
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut list as isize)) };
    list.retain(|window| switchable(*window));
    list
}

/// A window with a title that stands on its own: no tool's, no hidden Store program's, not the desktop itself.
fn switchable(window: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: plain questions about a window; `cloaked` is a local of the size given.
    let plain = unsafe {
        let _ = DwmGetWindowAttribute(
            window,
            DWMWA_CLOAKED,
            (&raw mut cloaked).cast(),
            u32::try_from(size_of::<u32>()).unwrap_or(4),
        );
        IsWindowVisible(window).as_bool()
            && GetWindowTextLengthW(window) > 0
            && GetWindow(window, GW_OWNER).is_err()
            && GetWindowLongPtrW(window, GWL_EXSTYLE) & WS_EX_TOOLWINDOW.0 as isize == 0
    };
    plain && cloaked == 0 && !of_the_desktop(window)
}

// --- The shell -------------------------------------------------------------------------------------------------------

/// The shell's thread: its objects want an apartment of their own.
fn shell() -> Shelf {
    // SAFETY: this thread's apartment, entered once and kept for its life.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    Shelf::new(installed)
}

/// Every program of the Start menu's folder.
fn installed() -> Vec<Entry> {
    // SAFETY: COM calls in the shell thread's apartment.
    let items = unsafe {
        SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)
            .and_then(|folder| folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems))
    };
    let items = match items {
        Ok(items) => items,
        Err(error) => {
            tracing::warn!(target: "screen", "the folder of programs cannot be read: {error}");
            return Vec::new();
        }
    };
    let mut entries = Vec::new();
    let mut next = [None];
    // SAFETY: as above; past the last one nothing is put into `next`.
    while unsafe { items.Next(&mut next, None) }.is_ok() {
        let [Some(item)] = &mut next else { break };
        entries.extend(entry_of(item));
        next = [None];
    }
    entries
}

fn entry_of(item: &IShellItem) -> Option<Entry> {
    // SAFETY: COM calls in the shell thread's apartment.
    let (name, place) =
        unsafe { (item.GetDisplayName(SIGDN_NORMALDISPLAY), item.GetDisplayName(SIGDN_PARENTRELATIVEPARSING)) };
    let (name, place) = (taken(name)?, taken(place)?);
    // A Store program is named by its own id, `package_publisher!program`; the others by the file they run.
    let target = property(item, &PKEY_Link_TargetParsingPath).filter(|_| !place.contains('!'));
    let file = target.and_then(|path| runs(file_of(&path), &property(item, &PKEY_Link_Arguments).unwrap_or_default()));
    let (id, file) = match file {
        Some(file) => (file.clone(), stem(&file).to_owned()),
        None => (place.clone(), String::new()),
    };
    Some(Entry { id, names: vec![name], file, start: place, ..Entry::default() })
}

/// A program's name as the shell shows it: a Store program's in the folder of programs, another's in its file.
fn name_of(id: &str, path: &str) -> Option<String> {
    let store = id.contains('!');
    let place = if store { format!("shell:AppsFolder\\{id}") } else { path.to_owned() };
    // SAFETY: COM calls in the shell thread's apartment.
    let item = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(place), None) }.ok()?;
    let name = if store {
        // SAFETY: as above.
        taken(unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) })
    } else {
        property(&item, &PKEY_FileDescription)
    };
    name.filter(|name| !name.trim().is_empty())
}

fn property(item: &IShellItem, key: &PROPERTYKEY) -> Option<String> {
    let item = item.cast::<IShellItem2>().ok()?;
    // SAFETY: a COM call in the shell thread's apartment; the key is a constant.
    taken(unsafe { item.GetString(key) })
}

/// A string the shell gave to keep: read and freed.
fn taken(text: windows::core::Result<PWSTR>) -> Option<String> {
    let text = text.ok().filter(|text| !text.is_null())?;
    // SAFETY: a zero-terminated string of the shell's, given to its caller to free, read once before that.
    unsafe {
        let read = text.to_string();
        CoTaskMemFree(Some(text.0.cast_const().cast()));
        read.ok()
    }
}

/// Where the program stands in the folder of programs. Two may run one file: the name tells them apart.
fn place_of(shelf: &mut Shelf, wanted: &Program) -> Option<String> {
    let named = |entries: &[Entry]| -> Option<usize> {
        let same = |entry: &Entry| entry.id == wanted.id;
        let named = |entry: &Entry| same(entry) && entry.name() == wanted.name;
        entries.iter().position(named).or_else(|| entries.iter().position(same))
    };
    Some(shelf.get(|entries| entries.get(named(entries)?))?.start)
}

/// Starts a program as the Start menu does. On a thread of its own: Windows holds the call while the person answers its
/// question about an administrator's rights, and the shell's thread has other questions to answer.
fn start(place: String) -> Result<(), String> {
    let (said, answer) = mpsc::channel();
    let starts = move || {
        // SAFETY: this thread's apartment, left when it was entered.
        let entered = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        let place = HSTRING::from(format!("shell:AppsFolder\\{place}"));
        let mut wanted = SHELLEXECUTEINFOW {
            cbSize: u32::try_from(size_of::<SHELLEXECUTEINFOW>()).unwrap_or(0),
            // An error is an answer, not a box on the screen; and the start is over before this thread is.
            fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
            lpVerb: w!("open"),
            lpFile: PCWSTR(place.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        // SAFETY: the strings live through the call; no window of ours owns what it shows.
        let started = unsafe { ShellExecuteExW(&raw mut wanted) };
        let _ = said.send(started.map_err(|error| error.to_string()));
        if entered.is_ok() {
            // SAFETY: as above.
            unsafe { CoUninitialize() };
        }
    };
    thread::Builder::new().name("screen-start".into()).spawn(starts).map_err(|error| error.to_string())?;
    let late = "Windows has not started it yet: it may be asking the person about an administrator's rights";
    answer.recv_timeout(START_WAIT).unwrap_or_else(|_| Err(late.into()))
}

// --- The keys --------------------------------------------------------------------------------------------------------

fn key_event(virtual_key: u16, up: bool) -> INPUT {
    // SAFETY: a plain lookup.
    let scan = unsafe { MapVirtualKeyW(u32::from(virtual_key), MAPVK_VK_TO_VSC) };
    // The arrows and their neighbours: without the mark they are the number pad's, and Alt with one of those types a
    // character by its code.
    let extended = matches!(virtual_key, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C);
    let mut flags = if extended { KEYEVENTF_EXTENDEDKEY } else { KEYBD_EVENT_FLAGS(0) };
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    let ki = KEYBDINPUT {
        wVk: VIRTUAL_KEY(virtual_key),
        wScan: u16::try_from(scan).unwrap_or(0),
        dwFlags: flags,
        ..Default::default()
    };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

/// An error when Windows took fewer: another desktop is in front (the lock screen, a question of its rights).
fn send(events: &[INPUT]) -> Result<(), String> {
    // SAFETY: keyboard and wheel events, with their size.
    let sent = unsafe { SendInput(events, i32::try_from(size_of::<INPUT>()).unwrap_or(0)) };
    if usize::try_from(sent).is_ok_and(|sent| sent == events.len()) {
        Ok(())
    } else {
        Err(format!("Windows took {sent} of {} events", events.len()))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
