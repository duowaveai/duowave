//! AT-SPI, the accessibility layer of a Linux desktop: programs tell what they show over a D-Bus of its own. On X11 a
//! press asks what is at its point; on both kinds of desktop the program in front and what has the keys are read here.
//!
//! GTK 4 counts a point from its window's corner and says nothing of the screen (it cannot know, on Wayland); the others
//! count from the screen's. All count in their own units, larger than a pixel on a magnified screen.
//!
//! A menu is no window its program lists, so nobody can be asked what is at a point of it. But GTK 3, Qt and Firefox tell
//! that an item took the keys when the pointer comes to it, and the pointer is there before the press is asked about.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use zbus::blocking::connection::Builder;
use zbus::blocking::{Connection, MessageIterator};
use zbus::export::serde::Serialize;
use zbus::message::Type;
use zbus::zvariant::{DynamicDeserialize, DynamicType, OwnedObjectPath, OwnedValue, Value};
use zbus::{MatchRule, Message};

use crate::linux::{Place, Rect};
use crate::process::Seen;
use crate::reader::Reader;
use crate::{Element, WAIT};

/// A thing on the screen: its program's name on the bus and its path there.
type Node = (String, OwnedObjectPath);

const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT: &str = "/org/a11y/atspi/accessible/root";
/// The path that stands for nothing.
const NOTHING: &str = "/org/a11y/atspi/null";
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const COMPONENT: &str = "org.a11y.atspi.Component";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// The layer's own switch, on the session's bus.
const SWITCH: &str = "org.a11y.Bus";
const SWITCH_PATH: &str = "/org/a11y/bus";
const STATUS: &str = "org.a11y.Status";
const ENABLED: &str = "IsEnabled";

/// How long one question to a program may take; `WAIT` bounds them all together.
const CALL_WAIT: Duration = Duration::from_millis(150);
/// How many windows of a program are looked into, how deep a point is followed, how many things a look for the focus or a
/// dialog's default button sees, and how many things up a press on a label looks for its button.
const WINDOWS: usize = 20;
const DEPTH: usize = 40;
const SEEN: usize = 250;
const PARENTS: usize = 3;
/// How many children of a thing are looked through one by one; of more its program is asked.
const MANY: i32 = 64;
/// How many unread focus events are kept.
const QUEUE: usize = 256;
/// How long the word of a menu's item under the pointer is waited for.
const HOVER: Duration = Duration::from_millis(120);
const HOVER_POLL: Duration = Duration::from_millis(10);
/// By how many pixels a popup's own size may differ from the one the X server knows.
const SLACK: f64 = 24.0;

/// Where a point is counted from (`AtspiCoordType`).
const FROM_SCREEN: u32 = 0;
const FROM_WINDOW: u32 = 1;

/// States, by their bits (`AtspiStateType`).
const ACTIVE: u64 = 1 << 1;
const FOCUSED: u64 = 1 << 12;
const SELECTED: u64 = 1 << 23;
const SHOWING: u64 = 1 << 25;
const IS_DEFAULT: u64 = 1 << 39;

/// The kinds of windows a Return may press a default button in (`AtspiRole`): alert, dialog, file chooser.
const DIALOGS: [u32; 3] = [2, 16, 19];
/// Items of a menu: with a check box, plain, with a radio button.
const ITEMS: [u32; 3] = [8, 35, 45];
/// A notebook: its pages are children of their tabs.
const TABS: u32 = 38;

/// The words the guard knows (touch/guard.rs), by `AtspiRole`'s numbers: programs name a role each in its own way
/// («button», «push button»), and the number is the same. Anything else is told by its number.
const ROLES: [(u32, &str); 31] = [
    (7, "check box"),
    (8, "menu item"),
    (11, "combo box"),
    (26, "icon"),
    (29, "label"),
    (31, "list"),
    (32, "list item"),
    (35, "menu item"),
    (37, "page tab"),
    (40, "password text"),
    (43, "push button"),
    (44, "radio button"),
    (45, "menu item"),
    (52, "entry"),
    (55, "table"),
    (56, "table cell"),
    (60, "terminal"),
    (61, "text"),
    (62, "toggle button"),
    (65, "tree"),
    (66, "tree"),
    (73, "paragraph"),
    (76, "entry"),
    (79, "entry"),
    (88, "link"),
    (91, "tree item"),
    (94, "document web"),
    (95, "document web"),
    (98, "list"),
    (129, "push button menu"),
    (130, "toggle button"),
];

/// GNOME's own shell and its helpers: their windows may say they are active under any program.
const SHELLS: [&str; 2] = ["gnome-shell", "mutter-x11-frames"];

static LAYER: Reader<Option<Layer>> = Reader::new("screen-atspi", || None);
static WATCH: Reader<Watch> = Reader::new("screen-watch", Watch::default);
/// What took the keys last, as its program told.
static TOLD: Mutex<Option<Node>> = Mutex::new(None);

/// What is at a point of the desktop, in this window.
pub(crate) fn element_at(place: Place, point: (i32, i32), pressed: fn(&str) -> bool) -> Option<Element> {
    ask(move |layer| layer.at_point(&place, point, pressed))
}

/// What has the keys in this window.
pub(crate) fn focused(place: Place, pressed: fn(&str) -> bool) -> Option<Element> {
    ask(move |layer| {
        let program = layer.program(place.process?)?;
        let window = layer.windows(&program, &place.title).into_iter().next()?;
        layer.focused(&program, &window, pressed)
    })
}

/// The process whose window is in front, and what has the keys there.
pub(crate) fn focused_in_front(pressed: fn(&str) -> bool) -> Option<(u32, Option<Element>)> {
    ask(move |layer| {
        let (program, window) = layer.in_front()?;
        Some((layer.process(&program.0)?, layer.focused(&program, &window, pressed)))
    })
}

/// The process whose window is in front.
pub(crate) fn process_in_front() -> Option<u32> {
    ask(|layer| {
        let (program, _) = layer.in_front()?;
        layer.process(&program.0)
    })
}

/// Programs show what they have only while the layer is on, and tell who took the keys only to one who asked. Off again
/// when DuoWave turned it on and reads no more.
pub(crate) fn watch(on: bool) {
    WATCH.tell(move |watch| {
        if let Err(error) = watch.set(on) {
            tracing::warn!(target: "screen", "the accessibility layer cannot be watched: {error}");
        }
    });
}

/// `watch(false)` for a program that ends: its threads end with it, so this one is waited for.
pub(crate) fn leave() {
    WATCH.ask(WAIT, |watch| watch.set(false).is_ok());
}

fn ask<T: Send + 'static>(read: impl FnOnce(&mut Layer) -> Option<T> + Send + 'static) -> Option<T> {
    LAYER
        .ask(WAIT, move |kept| {
            if kept.as_ref().is_none_or(|layer| layer.bus.is_closed()) {
                *kept = match connect() {
                    Ok(bus) => Some(Layer { bus, processes: HashMap::new(), toolkits: HashMap::new() }),
                    Err(error) => {
                        tracing::debug!(target: "screen", "no accessibility layer: {error}");
                        None
                    }
                };
            }
            read(kept.as_mut()?)
        })
        .flatten()
}

// --- The switch and the focus ----------------------------------------------------------------------------------------

/// What `watch` holds.
#[derive(Default)]
struct Watch {
    /// The bus the focus is told on, while it is.
    listens: Option<Connection>,
    /// The layer was off until DuoWave turned it on.
    turned_on: bool,
}

impl Watch {
    fn set(&mut self, on: bool) -> zbus::Result<()> {
        if !on {
            if let Some(bus) = self.listens.take() {
                // The thread that hears the focus ends with it.
                let _ = bus.close();
            }
            *told() = None;
            return if std::mem::take(&mut self.turned_on) { switch(false) } else { Ok(()) };
        }
        if !switched_on()? {
            switch(true)?;
            self.turned_on = true;
        }
        if self.listens.as_ref().is_none_or(Connection::is_closed) {
            self.listens = Some(listen()?);
        }
        Ok(())
    }
}

fn session() -> zbus::Result<Connection> {
    Builder::session()?.method_timeout(CALL_WAIT).build()
}

/// The layer's own bus; the desktop starts it when it is asked for.
fn connect() -> zbus::Result<Connection> {
    let told = session()?.call_method(Some(SWITCH), SWITCH_PATH, Some(SWITCH), "GetAddress", &())?;
    let address: String = told.body().deserialize()?;
    Builder::address(address.as_str())?.method_timeout(CALL_WAIT).build()
}

fn switched_on() -> zbus::Result<bool> {
    let asked = (STATUS, ENABLED);
    let told = session()?.call_method(Some(SWITCH), SWITCH_PATH, Some(PROPERTIES), "Get", &asked)?;
    Ok(bool::try_from(told.body().deserialize::<OwnedValue>()?)?)
}

fn switch(on: bool) -> zbus::Result<()> {
    let given = (STATUS, ENABLED, Value::from(on));
    session()?.call_method(Some(SWITCH), SWITCH_PATH, Some(PROPERTIES), "Set", &given).map(|_| ())
}

/// Hears who takes the keys, on a thread of its own, until the bus it returns is closed.
fn listen() -> zbus::Result<Connection> {
    let bus = connect()?;
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface("org.a11y.atspi.Event.Object")?
        .member("StateChanged")?
        .arg(0, "focused")?
        .build();
    let events = MessageIterator::for_match_rule(rule, &bus, Some(QUEUE))?;
    let wish = "object:state-changed:focused";
    bus.call_method(Some(REGISTRY), "/org/a11y/atspi/registry", Some(REGISTRY), "RegisterEvent", &wish)?;
    // An error is the bus's end.
    let hear = move || events.map_while(Result::ok).for_each(|event| keep(&event));
    thread::Builder::new().name("screen-focus".into()).spawn(hear)?;
    Ok(bus)
}

/// Keeps who took the keys.
fn keep(event: &Message) {
    let body = event.body();
    // What changed, on or off, a number, a value; then attributes, or in older programs the program's root.
    let taken = body
        .deserialize::<(String, i32, i32, OwnedValue, HashMap<String, OwnedValue>)>()
        .map(|told| told.1)
        .or_else(|_| body.deserialize::<(String, i32, i32, OwnedValue, Node)>().map(|told| told.1));
    let header = event.header();
    if let (Ok(1), Some(program), Some(path)) = (taken, header.sender(), header.path()) {
        *told() = Some((program.to_string(), path.to_owned().into()));
    }
}

fn told() -> MutexGuard<'static, Option<Node>> {
    TOLD.lock().unwrap_or_else(PoisonError::into_inner)
}

// --- The elements ----------------------------------------------------------------------------------------------------

struct Layer {
    bus: Connection,
    /// The programs' processes by their names on the bus.
    processes: HashMap<String, u32>,
    toolkits: HashMap<String, Toolkit>,
}

/// What a program draws with, where it matters for a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Toolkit {
    /// Answers with the first of the things that reach the point, and draws the last one over the others.
    Gtk3,
    /// Counts from its window's corner.
    Gtk4,
    Other,
}

impl Layer {
    fn at_point(&mut self, place: &Place, point: (i32, i32), pressed: fn(&str) -> bool) -> Option<Element> {
        let program = self.program(place.process?)?;
        let toolkit = self.toolkit(&program);
        if place.popup && toolkit != Toolkit::Gtk4 {
            if let Some(item) = self.told_at(&program, place, point, pressed) {
                return Some(item);
            }
        }
        let from = if toolkit == Toolkit::Gtk4 { FROM_WINDOW } else { FROM_SCREEN };
        let mut windows = self.windows(&program, &place.title);
        if from == FROM_SCREEN && windows.len() > 1 {
            // Two windows of a program may have one title.
            windows.sort_by_cached_key(|window| {
                let named = self.name(window).is_some_and(|name| name == place.title);
                (!named, self.extents(window, from).map_or(i64::MAX, |told| apart(told, place.at)))
            });
        }
        let node = windows.into_iter().find_map(|window| {
            let (x, y) = counted(place, self.extents(&window, from)?, from, point)?;
            if toolkit == Toolkit::Gtk3 {
                return Some(self.drawn_at(&window, x, y, &mut SEEN.clone()).unwrap_or(window));
            }
            let first = self.inside(&window, x, y, from)?;
            Some(self.innermost(first, x, y, from))
        })?;
        self.button_around(node, pressed)
    }

    /// The item of a menu under the pointer, by its program's own word; it comes a moment after the pointer.
    fn told_at(&self, program: &Node, place: &Place, point: (i32, i32), pressed: fn(&str) -> bool) -> Option<Element> {
        let until = Instant::now() + HOVER;
        loop {
            let node = told().clone().filter(|node| node.0 == program.0);
            let there =
                node.filter(|node| self.extents(node, FROM_SCREEN).is_some_and(|told| in_popup(told, place.at, point)));
            let item = there.and_then(|node| self.read(&node)).filter(|item| pressed(&item.role));
            if item.is_some() || Instant::now() >= until {
                return item;
            }
            thread::sleep(HOVER_POLL);
        }
    }

    /// The topmost thing of a GTK 3 program at the point: a popover lies over its window, a button over a list. None:
    /// only frames for other things are there. `left` — how many more things it may look at.
    fn drawn_at(&self, node: &Node, x: i32, y: i32, left: &mut usize) -> Option<Node> {
        let pages = self.role(node) == Some(TABS);
        let count = self.property(node, ACCESSIBLE, "ChildCount").and_then(|count| i32::try_from(count).ok());
        let children = match count {
            Some(count) if count > MANY => self.inside(node, x, y, FROM_SCREEN).into_iter().collect(),
            _ => self.children(node),
        };
        for child in children.into_iter().rev() {
            *left = left.checked_sub(1)?;
            let reaches = self.extents(&child, FROM_SCREEN).is_some_and(|at| at.holds(x, y))
                && self.states(&child) & SHOWING != 0;
            if !reaches && !pages {
                continue;
            }
            if child.0 != node.0 {
                // A page of WebKit, in a process of its own that answers for itself.
                return Some(self.innermost(child, x, y, FROM_SCREEN));
            }
            let within = self.drawn_at(&child, x, y, left);
            if within.is_some() {
                return within;
            }
            if reaches && self.says_what_it_is(&child) {
                return Some(child);
            }
        }
        None
    }

    /// Not only a frame for other things.
    fn says_what_it_is(&self, node: &Node) -> bool {
        self.role(node).is_some_and(|role| ROLES.iter().any(|(known, _)| *known == role)) || self.name(node).is_some()
    }

    /// From this thing to the innermost one at the point, as its program answers.
    fn innermost(&self, mut node: Node, x: i32, y: i32, from: u32) -> Node {
        for _ in 0..DEPTH {
            match self.inside(&node, x, y, from) {
                Some(inner) if inner != node => node = inner,
                _ => break,
            }
        }
        node
    }

    fn focused(&self, program: &Node, window: &Node, pressed: fn(&str) -> bool) -> Option<Element> {
        let told = told().clone().filter(|node| node.0 == program.0 && self.has_keys(node));
        let node = told.or_else(|| self.look(window, |states| states & FOCUSED != 0))?;
        let mut element = self.read(&node)?;
        if !pressed(&element.role) && self.role(window).is_some_and(|role| DIALOGS.contains(&role)) {
            let button = self.look(window, |states| states & IS_DEFAULT != 0);
            element.default_button = button.and_then(|button| self.name(&button));
        }
        Some(element)
    }

    /// Whether a thing that took the keys has them still. An item of a GTK 3 menu says it is only selected.
    fn has_keys(&self, node: &Node) -> bool {
        let states = self.states(node);
        states & FOCUSED != 0
            || (states & SELECTED != 0
                && states & SHOWING != 0
                && self.role(node).is_some_and(|role| ITEMS.contains(&role)))
    }

    /// The program in front and its window: the one that says it is active.
    fn in_front(&self) -> Option<(Node, Node)> {
        self.children(&registry()).into_iter().find_map(|program| {
            let windows = self.children(&program);
            let window = windows.into_iter().take(WINDOWS).find(|window| self.states(window) & ACTIVE != 0)?;
            let shell = self.name(&program).is_some_and(|name| SHELLS.contains(&name.as_str()));
            (!shell).then_some((program, window))
        })
    }

    /// The program of a process: the one that says it is, or the helper that speaks for a program in a box.
    fn program(&mut self, process: u32) -> Option<Node> {
        let programs = self.children(&registry());
        let of: Vec<Option<u32>> = programs.iter().map(|program| self.process(&program.0)).collect();
        let own = of.iter().position(|of| *of == Some(process)).or_else(|| {
            let seen = Seen::read(process);
            of.iter().position(|of| of.is_some_and(|of| seen.same_box(&Seen::read(of))))
        });
        programs.into_iter().nth(own?)
    }

    fn process(&mut self, name: &str) -> Option<u32> {
        if let Some(process) = self.processes.get(name) {
            return Some(*process);
        }
        let bus = ("org.freedesktop.DBus".to_owned(), OwnedObjectPath::try_from("/org/freedesktop/DBus").ok()?);
        let process = self.call(&bus, "org.freedesktop.DBus", "GetConnectionUnixProcessID", &name)?;
        self.processes.insert(name.to_owned(), process);
        Some(process)
    }

    fn toolkit(&mut self, program: &Node) -> Toolkit {
        if let Some(known) = self.toolkits.get(&program.0) {
            return *known;
        }
        let told = |name: &str| self.property(program, "org.a11y.atspi.Application", name);
        let text = |value: Option<OwnedValue>| value.and_then(|value| String::try_from(value).ok()).unwrap_or_default();
        let gtk = text(told("ToolkitName")).eq_ignore_ascii_case("gtk");
        let toolkit = match text(told("Version")).split('.').next() {
            Some("3") if gtk => Toolkit::Gtk3,
            Some("4") if gtk => Toolkit::Gtk4,
            _ => Toolkit::Other,
        };
        self.toolkits.insert(program.0.clone(), toolkit);
        toolkit
    }

    /// The program's windows: the one with this title first, then the active one.
    fn windows(&self, program: &Node, title: &str) -> Vec<Node> {
        let mut windows = self.children(program);
        windows.truncate(WINDOWS);
        windows.sort_by_cached_key(|window| {
            let named = !title.is_empty() && self.name(window).is_some_and(|name| name == title);
            (!named, self.states(window) & ACTIVE == 0)
        });
        windows
    }

    fn extents(&self, node: &Node, from: u32) -> Option<Rect> {
        let (left, top, width, height) = self.call(node, COMPONENT, "GetExtents", &from)?;
        Some(Rect { left, top, width, height })
    }

    /// What the thing has at the point.
    fn inside(&self, node: &Node, x: i32, y: i32, from: u32) -> Option<Node> {
        let found: Node = self.call(node, COMPONENT, "GetAccessibleAtPoint", &(x, y, from))?;
        (found.1.as_str() != NOTHING).then_some(found)
    }

    /// The thing itself, or the button it is a part of.
    fn button_around(&self, node: Node, pressed: fn(&str) -> bool) -> Option<Element> {
        let own = self.read(&node)?;
        let mut at = node;
        for _ in 0..PARENTS {
            if pressed(&own.role) {
                break;
            }
            let parent = self.property(&at, ACCESSIBLE, "Parent").and_then(|parent| Node::try_from(parent).ok());
            let Some(parent) = parent.filter(|parent| parent.1.as_str() != NOTHING) else { break };
            let read = self.read(&parent)?;
            if pressed(&read.role) {
                // A button without a name of its own is called by the words on it.
                let name = if read.name.is_empty() { own.name } else { read.name };
                return Some(Element { name, ..read });
            }
            at = parent;
        }
        Some(own)
    }

    /// The first shown thing of a window with such states.
    fn look(&self, window: &Node, wanted: impl Fn(u64) -> bool) -> Option<Node> {
        let mut left = vec![window.clone()];
        let mut seen = 0;
        while let Some(node) = left.pop() {
            seen += 1;
            if seen > SEEN {
                return None;
            }
            let states = self.states(&node);
            if wanted(states) {
                return Some(node);
            }
            // What is not shown has no keys; a window itself may not say it is shown.
            if states & SHOWING != 0 || node == *window {
                left.extend(self.children(&node).into_iter().rev());
            }
        }
        None
    }

    fn read(&self, node: &Node) -> Option<Element> {
        let role = self.role(node)?;
        let known = ROLES.iter().find(|(number, _)| *number == role);
        let name = self.name(node).or_else(|| self.words(node, "Description")).unwrap_or_default();
        Some(Element {
            role: known.map_or_else(|| format!("role {role}"), |(_, role)| (*role).into()),
            name,
            ..Element::default()
        })
    }

    fn role(&self, node: &Node) -> Option<u32> {
        self.call(node, ACCESSIBLE, "GetRole", &())
    }

    fn name(&self, node: &Node) -> Option<String> {
        self.words(node, "Name")
    }

    /// A property that is a text; None when it is empty.
    fn words(&self, node: &Node, name: &str) -> Option<String> {
        let text = String::try_from(self.property(node, ACCESSIBLE, name)?).ok()?;
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    }

    /// Two numbers of 32 bits, the lower one first.
    fn states(&self, node: &Node) -> u64 {
        let told: Vec<u32> = self.call(node, ACCESSIBLE, "GetState", &()).unwrap_or_default();
        told.iter().take(2).rev().fold(0, |states, half| (states << 32) | u64::from(*half))
    }

    fn children(&self, node: &Node) -> Vec<Node> {
        let mut children: Vec<Node> = self.call(node, ACCESSIBLE, "GetChildren", &()).unwrap_or_default();
        children.retain(|child| child.1.as_str() != NOTHING);
        children
    }

    fn property(&self, node: &Node, interface: &str, name: &str) -> Option<OwnedValue> {
        self.call(node, PROPERTIES, "Get", &(interface, name))
    }

    fn call<B, R>(&self, node: &Node, interface: &str, method: &str, given: &B) -> Option<R>
    where
        B: Serialize + DynamicType,
        R: for<'body> DynamicDeserialize<'body>,
    {
        let told = self.bus.call_method(Some(node.0.as_str()), node.1.as_str(), Some(interface), method, given).ok()?;
        told.body().deserialize().ok()
    }
}

/// The point as the program counts it, in the window that says it stands at `told`; None: that is another window than
/// the one at `place`. A popup has no title to know it by, so its size has to be the same.
fn counted(place: &Place, told: Rect, from: u32, (x, y): (i32, i32)) -> Option<(i32, i32)> {
    let [left, right, top, bottom] = if from == FROM_WINDOW { place.shadow } else { [0; 4] };
    let own = Rect {
        left: place.at.left + left,
        top: place.at.top + top,
        width: place.at.width - left - right,
        height: place.at.height - top - bottom,
    };
    // How many pixels the program's own unit has, in quarters: 1 on an ordinary screen. A window's own size and the X
    // server's differ by a frame or a shadow.
    let unit = if told.width > 0 { f64::from(own.width) / f64::from(told.width) } else { 1.0 };
    let unit = ((unit * 4.0).round() / 4.0).max(1.0);
    let near = |pixels: i32, units: i32| (f64::from(pixels) - f64::from(units) * unit).abs() <= SLACK;
    if place.popup && !(near(own.width, told.width) && near(own.height, told.height)) {
        return None;
    }
    let (x, y) = if from == FROM_WINDOW { (x - own.left, y - own.top) } else { (x, y) };
    let units = |pixels: i32| (f64::from(pixels) / unit).floor() as i32;
    Some((units(x), units(y)))
}

/// Whether a menu's item that says it stands at `told` is in this popup, under this point. How many pixels its unit has is
/// not said: the point itself tells.
fn in_popup(told: Rect, popup: Rect, (x, y): (i32, i32)) -> bool {
    (4..=12).map(|quarters| f64::from(quarters) / 4.0).any(|unit| {
        let pixels = |units: i32| (f64::from(units) * unit).round() as i32;
        let at = Rect {
            left: pixels(told.left),
            top: pixels(told.top),
            width: pixels(told.width),
            height: pixels(told.height),
        };
        let edge = |far: i32, size: i32| far.saturating_add(size).saturating_sub(1);
        at.holds(x, y) && popup.holds(at.left, at.top) && popup.holds(edge(at.left, at.width), edge(at.top, at.height))
    })
}

/// How far apart two windows stand.
fn apart(one: Rect, other: Rect) -> i64 {
    let between = |one: i32, other: i32| (i64::from(one) - i64::from(other)).abs();
    between(one.left, other.left) + between(one.top, other.top)
}

fn registry() -> Node {
    (REGISTRY.to_owned(), OwnedObjectPath::try_from(ROOT).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, width: i32, height: i32) -> Rect {
        Rect { left, top, width, height }
    }

    #[test]
    fn a_point_is_counted_as_the_program_counts_it() {
        let window = Place { at: rect(100, 50, 800, 600), ..Place::default() };
        assert_eq!(counted(&window, rect(100, 50, 800, 600), FROM_SCREEN, (300, 200)), Some((300, 200)));
        let framed = rect(98, 20, 804, 632);
        assert_eq!(counted(&window, framed, FROM_SCREEN, (300, 200)), Some((300, 200)), "with the manager's frame");
        assert_eq!(counted(&window, rect(50, 25, 400, 300), FROM_SCREEN, (300, 200)), Some((150, 100)), "twice larger");
        let shadowed = Place { shadow: [26, 26, 23, 29], ..window.clone() };
        assert_eq!(counted(&shadowed, rect(0, 0, 748, 548), FROM_WINDOW, (300, 200)), Some((174, 127)));
        assert_eq!(counted(&shadowed, rect(0, 0, 374, 274), FROM_WINDOW, (300, 200)), Some((87, 63)));
        assert_eq!(counted(&window, Rect::default(), FROM_SCREEN, (300, 200)), Some((300, 200)), "it says no size");
    }

    #[test]
    fn a_menus_item_is_the_one_under_the_pointer() {
        let popup = rect(301, 339, 343, 361);
        assert!(in_popup(rect(301, 519, 343, 25), popup, (400, 531)));
        assert!(!in_popup(rect(301, 494, 343, 25), popup, (400, 531)), "the item the pointer left");
        assert!(!in_popup(rect(100, 500, 600, 40), popup, (400, 531)), "a row of the window under the menu");
        let twice = rect(602, 678, 686, 722);
        assert!(in_popup(rect(301, 519, 343, 25), twice, (800, 1062)), "on a screen twice larger");
        assert!(!in_popup(rect(i32::MIN, i32::MIN, 1, 1), popup, (400, 531)), "it is not shown");
    }

    #[test]
    fn a_popup_is_the_one_of_its_size() {
        let menu = Place { at: rect(400, 300, 220, 340), popup: true, ..Place::default() };
        assert_eq!(counted(&menu, rect(100, 50, 800, 600), FROM_SCREEN, (410, 310)), None, "the window under the menu");
        assert_eq!(counted(&menu, rect(400, 300, 220, 336), FROM_SCREEN, (410, 310)), Some((410, 310)));
        assert_eq!(counted(&menu, rect(200, 150, 110, 170), FROM_SCREEN, (410, 310)), Some((205, 155)));
    }
}
