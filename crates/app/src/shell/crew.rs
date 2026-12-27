//! The Crew look (Charles, 27 Dec: "a version of the app like this ... the same UI, UX, and
//! avatars"): the sidebar is a crew of bunnies, each keeping one folder (or one of your agents) with
//! its chats nested under it; the open bunny's chats are the tabs; the bunny itself sits on the chat
//! box and its face says what it is doing. Dark, flat, pixel lettering for names.
//!
//! It is a look (Settings > Appearance > Look), not a second app: streams, panels, the terminal
//! and the pages are the same ones. The bunnies are ours (`tools/crew/build.py`).

use super::crewside::Now;
use super::*;
use gpui_kit::prelude::FluentBuilder;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// The pixel face for names, counts and the effort.
pub(crate) const PIXEL: &str = "Silkscreen";
/// The tabs' row, over the card.
pub(super) const TOP: f32 = 40.0;
/// The sidebar's width in this look, and the least that holds its toolbar.
pub(super) const SIDE_W: f32 = 324.0;
pub(super) const SIDE_MIN: f32 = 300.0;
/// The big bunny's square, and the room under it the transcript's last reply keeps.
/// How far each card under a closed bunny shows.
const PEEK: f32 = 7.0;
/// The frame showing right of the card and under it, and the card's corners.
const INSET: f32 = 8.0;
/// The folded sidebar.
pub(super) const RAIL: f32 = 56.0;
pub(super) const CARD_R: f32 = 12.0;
/// The chat / canvas switch.
pub(super) const VIEW_W: f32 = 66.0;
pub(super) const BUNNY: f32 = 136.0;
const LEDGE: f32 = 112.0;
/// A toolbar cell with no label.
const CELL: f32 = 28.0;
/// What the notch keeps free at its end for its buttons.
const TOOLS_ROOM: f32 = 92.0;
/// Chats listed under a bunny before "Show all".
const NESTED: usize = 3;

static ON: AtomicBool = AtomicBool::new(false);

/// Whether the look is on, for what has no `Cauldron` at hand (the palette).
pub(crate) fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

pub(crate) fn set_on(v: bool) {
    ON.store(v, Ordering::Relaxed)
}

/// The dark theme's tones here: a near-black frame, the card a hair off it.
pub(crate) const DARK: Palette = Palette {
    bg: Rgb::hex(0x050505),
    frame: Rgb::hex(0x050505),
    card: Rgb::hex(0x171717),
    panel: Rgb::hex(0x0f0f10),
    raised: Rgb::hex(0x222222),
    ..tokens::DARK
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Face {
    Calm,
    Blink,
    Happy,
    Work,
    Talk,
    Sleepy,
    Oops,
    Curious,
}

macro_rules! coats {
    ($($name:literal),*) => {
        [$([
            coats!(@ $name "calm"), coats!(@ $name "blink"), coats!(@ $name "happy"), coats!(@ $name "work"),
            coats!(@ $name "talk"), coats!(@ $name "sleepy"), coats!(@ $name "oops"), coats!(@ $name "curious"),
        ]),*]
    };
    (@ $name:literal $mood:literal) => {
        (
            include_bytes!(concat!("../../assets/crew/", $name, "-", $mood, ".png")) as &[u8],
            include_bytes!(concat!("../../assets/crew/", $name, "-", $mood, "-face.png")) as &[u8],
        )
    };
}
/// By coat, then mood (`Face`'s order): the bust and the close crop.
static ART: [[(&[u8], &[u8]); 8]; 8] = coats!("snow", "ink", "clay", "latte", "rose", "moss", "storm", "plum");
/// Each coat's scarf, for its name in the reply strip.
const SCARF: [u32; 8] = [0xff7a66, 0xe8a838, 0x5fb7ff, 0x8ee08a, 0x5fd0d4, 0xd98af0, 0xff9f5a, 0xe6cd45];

pub(super) fn art(coat: usize, face: Face, close: bool) -> Arc<Image> {
    static CACHE: OnceLock<Mutex<HashMap<(usize, usize, bool), Arc<Image>>>> = OnceLock::new();
    let mut m = CACHE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    m.entry((coat, face as usize, close))
        .or_insert_with(|| {
            let (bust, crop) = ART[coat][face as usize];
            Arc::new(Image::from_bytes(ImageFormat::Png, if close { crop } else { bust }.to_vec()))
        })
        .clone()
}

/// One bunny: a folder's chats, one of your agents', or (the chief) those with neither.
pub(crate) struct Bunny<'a> {
    pub key: String,
    pub name: String,
    pub coat: usize,
    pub folder: Option<String>,
    /// Newest first.
    pub chats: Vec<&'a ThreadInfo>,
}

pub(crate) const CHIEF: &str = "chief";

/// Which coat each key wears: the chief is snow; the rest take the coat their name hashes to, or
/// the next free one. `keys` come oldest first, so a new bunny never changes another's coat.
pub(super) fn dress(keys: &[&str]) -> HashMap<String, usize> {
    let mut out = HashMap::new();
    let mut taken = HashSet::new();
    for k in keys {
        if *k == CHIEF {
            out.insert(k.to_string(), 0);
            continue;
        }
        let h = k.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
        let start = ((h >> 32) % 7) as usize;
        let coat = (0..7).map(|i| 1 + (start + i) % 7).find(|c| !taken.contains(c)).unwrap_or(1 + start);
        taken.insert(coat);
        out.insert(k.to_string(), coat);
    }
    out
}

pub(super) fn leaf(p: &str) -> String {
    p.rsplit(['/', '\\']).find(|s| !s.is_empty()).unwrap_or(p).to_string()
}

pub(super) fn ago(ms: u64, now: u64) -> String {
    let m = now.saturating_sub(ms) / 60_000;
    match m {
        0..=2 => "now".into(),
        3..=59 => format!("{m}m"),
        60..=1439 => format!("{}h", m / 60),
        _ => format!("{}d", m / 1440),
    }
}

/// The toolbar's motion: the open item and the one before it, and the grey cell under the pointer.
#[derive(Default)]
pub(crate) struct Nav {
    on: usize,
    was: usize,
    since: Option<Instant>,
    hover: Option<usize>,
    /// The hover cell: where it is drawn, where its slide began and when.
    at: (f32, f32),
    from: (f32, f32),
    slid: Option<Instant>,
    /// How far the open item's white pill has given way to the hover cell.
    veil: (f32, Option<Instant>),
}

/// A message being replied to: its id, who wrote it, and its first words.
#[derive(Clone)]
pub(crate) struct Quote {
    pub thread: String,
    pub id: String,
    pub text: String,
}

#[derive(Default)]
pub(crate) struct Crew {
    pub on: bool,
    nav: Nav,
    /// The bunny whose chats the tabs show; it stays while a new chat is being written.
    pub(super) cur: Option<String>,
    /// Bunnies folded by hand, and those showing every chat.
    pub(super) folded: HashSet<String>,
    all: HashSet<String>,
    back: Vec<String>,
    fwd: Vec<String>,
    last: Option<String>,
    pub(super) blink: bool,
    blinker: Option<Task<()>>,
    /// When the big bunny was last petted (it is pleased for a moment).
    pet: Option<Instant>,
    /// When the chat / canvas switch was last thrown (its knob slides then).
    flip: Option<Instant>,
    pub quote: Option<Quote>,
    /// The new chat is a new project's first: its bunny is not in the crew yet.
    pub hire: bool,
    /// The Cauldron workspace: the chief's folder.
    pub home: Option<String>,
    /// What the new chat's box last said while empty.
    pub(super) says: String,
    /// The bunny whose card shows beside the rail, and the wait before it shows or goes.
    pub(super) peek: Option<String>,
    pub(super) peek_wait: Option<Task<()>>,
    /// The new chat's folder follows what is typed, until one is picked: the text last read, and the
    /// folder it gave.
    pub(super) auto: bool,
    pub(super) guess: (String, Option<String>),
    /// What each working chat is doing, and when that was read.
    pub(super) doing: HashMap<String, String>,
    pub(super) read_at: Option<Instant>,
    /// Now shows every row.
    pub(super) now_all: bool,
    /// The page menu that is open (pagekit.rs).
    pub(super) pop: Option<&'static str>,
    /// The Usage page (spend.rs).
    pub(super) spend: super::spend::State,
    /// Every agent, and the crew (its captain) the sidebar shows alone.
    pub(super) roster: Vec<backspace_core::agents::Agent>,
    pub(super) pick: Option<String>,
    /// The Crews page (crews.rs): the crew it is on, the form when open, and the agent whose
    /// removal waits for a second press.
    pub(super) at: Option<String>,
    pub(super) form: Option<super::crews::Form>,
    pub(super) confirm: Option<String>,
    /// A second chat docked beside the open one (sidechat.rs).
    pub(super) dock: super::sidechat::Dock,
    /// The card that answers a waiting chat from the sidebar (quiz.rs).
    pub(super) ask: super::quiz::Peek,
    /// Wakes the window so a bunny that waits hops again.
    pub(super) hops: Option<Task<()>>,
    /// The chat being dragged off the sidebar.
    pub(super) drag: Option<String>,
    /// Your picture stays on the new chat's page and never goes under a chat.
    pub(super) bg_off: bool,
    /// The version of a picture its card shows, and the file lists unfolded, by their first file (artifact.rs).
    pub(super) shown: HashMap<std::path::PathBuf, usize>,
    /// How far the open chat could scroll at the last render, and when its reply was last growing.
    pub(super) tail: std::cell::Cell<(Pixels, Option<Instant>)>,
    /// The window is low, and the plan was opened there all the same.
    pub(super) low: bool,
    pub(super) plan_low: bool,
    /// What the desktop was told, and the recap (notices.rs).
    pub(super) news: super::notices::News,
    /// The first launch's page was answered (welcome.rs).
    pub(super) greeted: bool,
    /// Routines shows its board; read from prefs once.
    pub(super) board: Option<bool>,
}

pub(super) const NAV: [(&str, &str); 4] = [("", "Chats"), ("bs/robot.svg", "Crews"), ("bs/tasks.svg", "Routines"), ("bs/books.svg", "Library")];

/// A toolbar item's mark; the first is the logo, black on the white pill and white off it
/// (Charles, 27 Dec), a little larger as it is all line.
pub(super) fn nav_mark(path: &'static str, color: Hsla) -> Svg {
    if path.is_empty() { super::brand::line(19., color).mx(px(-2.)) } else { mark(path, 15., color) }
}

pub(super) fn mark(path: &'static str, size: f32, color: Hsla) -> Svg {
    svg().path(path).size(px(size)).flex_none().text_color(color)
}

/// A small round button, as the look draws them.
pub(super) fn round(id: impl Into<ElementId>, icon: &str, label: &'static str, pal: &'static Palette) -> Stateful<Div> {
    div().id(id).size(px(26.)).flex_none().flex().items_center().justify_center().rounded_full().cursor_pointer().occlude().hover(|d| d.bg(ca(pal.fg, 0.09))).pressed().aria_label(label).child(glyph(icon, 14., c(pal.fg3)))
}

impl Crew {
    /// Where the rail's pill slides from, and since when (the toolbar's own motion, crew_tick).
    pub(super) fn rail_from(&self, sel: usize) -> (usize, Option<Instant>) {
        if self.nav.on == sel { (self.nav.was, self.nav.since) } else { (sel, None) }
    }
}

fn mix_rect(a: (f32, f32), b: (f32, f32), t: f32) -> (f32, f32) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

impl Cauldron {
    /// Which bunny a stream belongs to; a side stream goes with its main.
    pub(super) fn bunny_key(&self, t: &ThreadInfo, all: &[ThreadInfo]) -> String {
        let t = t.side_of.as_deref().and_then(|m| all.iter().find(|x| x.id == m)).unwrap_or(t);
        if let Some(a) = t.agent.as_deref().filter(|a| self.agent_cached(a).is_some()) {
            return format!("agent:{a}");
        }
        t.project.as_deref().filter(|p| self.crew.home.as_deref() != Some(*p)).map_or_else(|| CHIEF.to_string(), |p| format!("dir:{p}"))
    }

    /// A bunny's chats with its main one first, then the newest (Charles, 27 Dec: "Main chat should
    /// always be the 1st thread / pill"). The main one is the chat titled Main chat, else the
    /// bunny's oldest that is not a side stream.
    pub(super) fn main_first<'a>(chats: &[&'a ThreadInfo]) -> Vec<&'a ThreadInfo> {
        let named = |t: &ThreadInfo| t.title.trim().eq_ignore_ascii_case("main chat");
        let mut out = chats.to_vec();
        if let Some(i) = (0..out.len()).min_by_key(|&i| (!named(out[i]), out[i].side_of.is_some(), out[i].created)) {
            let main = out.remove(i);
            out.insert(0, main);
        }
        out
    }

    /// The crew: the chief, always there and always first (Charles, 27 Dec), then the one with the
    /// newest chat.
    pub(super) fn bunnies(&self) -> Vec<Bunny<'_>> {
        let Threads::Ready(v) = &self.threads else { return Vec::new() };
        let now = backspace_core::chat::now_ms();
        let mut by: BTreeMap<String, Vec<&ThreadInfo>> = BTreeMap::new();
        by.insert(CHIEF.into(), Vec::new());
        for t in v.iter().filter(|t| (!t.archived && !threads::snoozed(t, now)) || self.open.as_deref() == Some(t.id.as_str())) {
            by.entry(self.bunny_key(t, v)).or_default().push(t);
        }
        // An agent you have not talked to yet has its bunny too.
        for a in &self.crew.roster {
            by.entry(format!("agent:{}", a.id)).or_default();
        }
        let first = |k: &str, ts: &[&ThreadInfo]| ts.iter().map(|t| t.created).min().unwrap_or(if k == CHIEF { 0 } else { u64::MAX });
        let mut age: Vec<(u64, &str)> = by.iter().map(|(k, ts)| (first(k, ts), k.as_str())).collect();
        age.sort();
        let coats = dress(&age.iter().map(|a| a.1).collect::<Vec<_>>());
        let mut out: Vec<Bunny> = by
            .into_iter()
            .map(|(key, mut chats)| {
                chats.sort_by(|a, b| b.updated.cmp(&a.updated));
                let name = match key.split_once(':') {
                    Some(("agent", id)) => self.agent_cached(id).map_or_else(|| id.to_string(), |a| a.name),
                    Some((_, p)) => leaf(p),
                    None => "Chief".into(),
                };
                let own = || key.strip_prefix("agent:").and_then(|id| self.crew.roster.iter().find(|a| a.id == id)).and_then(|a| a.lead.as_ref().map(|l| l.project.clone()).or_else(|| a.shared.first().cloned()));
                let folder = chats.iter().find_map(|t| t.project.clone()).or_else(own).filter(|_| key != CHIEF);
                Bunny { coat: coats[&key], key, name, folder, chats }
            })
            .collect();
        out.sort_by_key(|k| (k.key != CHIEF, std::cmp::Reverse(k.chats.first().map_or(0, |t| t.updated))));
        out
    }

    /// The bunny on duty: the open stream's, else the one a new chat is being written to.
    pub(super) fn bunny_now(&self) -> Option<Bunny<'_>> {
        let mut bunnies = self.bunnies();
        let i = match (&self.open, &self.crew.cur) {
            (Some(o), _) => bunnies.iter().position(|k| k.chats.iter().any(|t| &t.id == o)),
            (None, Some(k)) => bunnies.iter().position(|x| &x.key == k),
            _ => None,
        }
        .or_else(|| bunnies.iter().position(|k| k.key == CHIEF))?;
        Some(bunnies.swap_remove(i))
    }

    /// Once a frame: the bunny on duty, the back and forward lists, and the blink.
    pub(super) fn crew_tick(&mut self, cx: &mut Context<Self>) {
        self.crew.home.get_or_insert_with(|| Prefs::default_workspace().display().to_string());
        self.crew_follow(cx);
        self.crew_watch();
        self.read_limits(cx);
        if self.start.providers.is_empty() && self.first_run() {
            self.load_providers(cx);
        }
        // The open sidebar's toolbar keeps this itself, as it is drawn.
        let sel = self.nav_at();
        let n = &mut self.crew.nav;
        if n.on != sel && (!self.sidebar_open || self.sidebar_w < metric::SIDEBAR_MIN_W) {
            (n.was, n.on, n.since) = (n.on, sel, Some(Instant::now()));
        }
        if self.open.is_some() {
            self.crew.cur = self.bunny_now().map(|k| k.key);
        }
        if self.open != self.crew.last {
            if let (Some(was), true) = (self.crew.last.take(), self.open.is_some()) {
                self.crew.back.push(was);
                self.crew.fwd.clear();
            }
            if self.open.is_some() {
                self.crew.last = self.open.clone();
            }
        }
        if self.crew.quote.as_ref().is_some_and(|q| self.open.as_deref() != Some(q.thread.as_str())) {
            self.crew.quote = None;
        }
        if self.crew.blinker.is_none() && !cx.reduce_motion() {
            self.crew.blinker = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                // Uneven, so it does not read as a metronome.
                for wait in [3400u64, 5200, 240, 4100].into_iter().cycle() {
                    for (ms, shut) in [(wait, true), (130, false)] {
                        cx.background_executor().timer(Duration::from_millis(ms)).await;
                        if this.update(cx, |t, cx| (t.crew.blink = shut, cx.notify())).is_err() {
                            return;
                        }
                    }
                }
            }));
        }
    }

    /// The solved panes, moved to where this look wants them: the card under the tabs' row, a little
    /// in from the window's right and bottom edges (Charles, 27 Dec), and the sidebar's own buttons in its toolbar.
    pub(super) fn crew_frame(&self, s: &mut Frame, w: f32, h: f32) {
        let wide = s.sidebar.filter(|p| p.rect.w >= metric::SIDEBAR_MIN_W);
        let rail = s.sidebar.filter(|_| wide.is_none());
        // The side panel and the terminal keep the same gap: to the edges, and to the card.
        if let Some(p) = &mut s.support {
            p.rect.w -= INSET - metric::FRAME;
            p.rect.h = p.rect.h.min(h - INSET - p.rect.y);
        }
        let right = s.support.map_or(w, |p| p.rect.x).min(w) - INSET;
        let bottom = s.dock.map_or(h, |p| p.rect.y).min(h) - INSET;
        // Beside the open sidebar the card touches it; with that folded away it has the same gap there.
        let x = if wide.is_some() { (s.main.x - metric::GAP).max(0.0) } else if let Some(p) = rail { p.rect.w.max(RAIL) } else { s.main.x.max(INSET) };
        s.main = Rect::new(x, 0.0, right - x, bottom);
        if let Some(p) = &mut s.sidebar {
            p.rect.y = 0.0;
            p.rect.h = h;
            p.rect.w = p.rect.w.max(RAIL);
        }
        if let Some(p) = &mut s.dock {
            p.rect.x = x;
            p.rect.w = right - x;
            p.rect.h -= INSET - metric::FRAME;
        }
        s.title = None;
        s.tabs.y = 6.0;
        s.search_button.y = 6.0;
        s.sidebar_button.y = 6.0;
        if let Some(b) = &mut s.new_button {
            b.rect.y = 6.0;
        }
        if let Some(l) = &mut s.lights {
            l.rect.y = 14.0;
        }
        if let (Some(cp), true) = (&mut s.caps, s.notch.is_none()) {
            cp.rect.y = 3.0;
            cp.rect.x += if s.support.is_some() { 0.0 } else { metric::FRAME };
        }
        if let Some(p) = wide {
            s.sidebar_button.x = p.rect.right() - 36.0;
            s.tabs.x = x + 8.0;
        }
        if rail.is_some() {
            // The button heads the rail, under the Mac's lights.
            s.sidebar_button = Rect::new((RAIL - metric::SBTN) / 2.0, if s.lights.is_some() { 42.0 } else { 6.0 }, metric::SBTN, metric::SBTN);
            s.tabs.x = x + if s.lights.is_some() { 24.0 } else { 8.0 };
        }
        let col = self.notch_w(s.main.w);
        s.tools = Rect::new(x + (s.main.w + col) / 2.0 - 10.0 - metric::TOOLS_W, TOP + 2.0, metric::TOOLS_W, metric::TAB_H);
    }

    /// The reading column's width in a card `w` wide; the notch above it is as wide.
    fn crew_col(&self, w: f32) -> f32 {
        thread::REPLY_W.min(w - 2.0 * 18.0)
    }

    /// The notch's width: the column's over a chat. Over a new chat, whose box says where it will
    /// run, only what the panes' buttons and the subscriptions need.
    fn notch_w(&self, w: f32) -> f32 {
        let col = self.crew_col(w);
        if self.open.is_some() {
            return col;
        }
        (metric::TOOLS_W + 24.0 + 122.0 * self.usage_left().len().min(2) as f32).min(col)
    }

    // ---- the sidebar ------------------------------------------------------------------------

    pub(super) fn nav_at(&self) -> usize {
        // Usage opens from the foot, so nothing up here stands for it (Charles, 27 Dec: "ça fait
        // doublon").
        match FUNCTIONS[self.section].1 {
            "Agents" if self.autos_page => 2,
            "Agents" => 1,
            "Library" => 3,
            _ => 0,
        }
    }

    pub(super) fn nav_go(&mut self, i: usize, cx: &mut Context<Self>) {
        self.settings = None;
        match i {
            1 => self.open_crews(None, cx),
            2 => self.open_automations_page(cx),
            3 => self.select_section(section_of("Library"), cx),
            _ => self.select_section(0, cx),
        }
        cx.notify();
    }

    /// Shows the rail or the whole sidebar; one dragged down to the rail opens at its usual width.
    pub(super) fn crew_fold(&mut self, cx: &mut Context<Self>) {
        self.crew.peek = None;
        if self.sidebar_w < metric::SIDEBAR_MIN_W {
            self.sidebar_w = SIDE_W;
            self.sidebar_open = true;
        } else {
            self.sidebar_open = !self.sidebar_open;
        }
        cx.notify();
    }

    /// The toolbar (Charles's second recording): icons, the open one a white pill that grows its
    /// name. A grey cell follows the pointer from icon to icon, and while it is on another icon
    /// the white pill steps back. A click moves the pill there and the row makes room.
    #[inline(never)]
    pub(super) fn crew_nav(&mut self, left: f32, now: Instant, still: bool, pal: &'static Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        const MS: u64 = 260;
        const SLIDE: u64 = 180;
        let sel = self.nav_at();
        // Usage and Settings open from the foot: nothing up here is lit while they show.
        let off = self.usage_page || self.settings.is_some();
        let names: Vec<f32> = NAV
            .iter()
            .map(|(_, l)| {
                let run = TextRun { len: l.len(), font: Font { weight: FontWeight::MEDIUM, features: sans_features(), ..font(SANS) }, color: c(pal.fg), background_color: None, underline: None, strikethrough: None };
                f32::from(window.text_system().shape_line(SharedString::from(*l), px(12.), &[run], None).width).ceil() + 7.0
            })
            .collect();
        let n = &mut self.crew.nav;
        if n.on != sel {
            (n.was, n.on, n.since) = (n.on, sel, (!still).then_some(now));
        }
        let k = crate::motion::ease_between(0.0, 1.0, n.since, now, MS);
        let mut cells: Vec<(f32, f32)> = Vec::new();
        let mut x = 0.0;
        for i in 0..NAV.len() {
            let open = if off { 0.0 } else if i == n.on { k } else if i == n.was { 1.0 - k } else { 0.0 };
            let w = CELL + names[i] * open;
            cells.push((x, w));
            x += w;
        }
        let pill = mix_rect(cells[n.was], cells[n.on], k);
        let other = n.hover.filter(|h| *h != n.on);
        let veil = crate::motion::ease_between(n.veil.0, if other.is_some() { 1.0 } else { 0.0 }, n.veil.1, now, SLIDE);
        if let Some(h) = other {
            n.at = mix_rect(n.from, cells[h], crate::motion::ease_between(0.0, 1.0, n.slid, now, SLIDE));
        }
        let going = |t: Option<Instant>, ms: u64| t.is_some_and(|t| crate::motion::run(now, t, ms) < 1.0);
        if going(n.since, MS) || going(n.slid, SLIDE) || going(n.veil.1, SLIDE) {
            window.request_animation_frame();
        }
        let (at, on_i, was_i) = (n.at, n.on, n.was);
        let dark = pal.panel.0 < 0x80;
        let (paper, ink) = if dark { (Rgb::hex(0xf6f6f7), Rgb::hex(0x0b0b0b)) } else { (Rgb::hex(0x1c1c1f), Rgb::hex(0xffffff)) };
        let mut row = div()
            .id("crew-nav")
            .absolute()
            .left(px(left))
            .top(px(5.))
            .h(px(30.))
            .w(px(x + 4.0))
            .rounded_full()
            .bg(ca(pal.fg, 0.05 * (1.0 - veil)))
            .border_1()
            .border_color(ca(pal.fg, 0.03 + 0.06 * veil))
            .occlude()
            .child(div().absolute().left(px(at.0 + 1.0)).top(px(1.)).w(px(at.1)).h(px(26.)).rounded_full().bg(ca(pal.fg, 0.13 * veil)))
            .child(div().absolute().left(px(pill.0 + 1.0)).top(px(1.)).w(px(pill.1)).h(px(26.)).rounded_full().when(!off, |d| d.bg(ca(paper, 1.0 - veil))));
        for (i, (icon, label)) in NAV.into_iter().enumerate() {
            let (cx0, cw) = cells[i];
            let lit = if off { 0.0 } else if i == on_i { k } else if i == was_i { 1.0 - k } else { 0.0 };
            let col = if lit > 0.5 { thread::mix(pal.fg, ink, 1.0 - veil) } else { c(pal.fg3) };
            row = row.child(
                div()
                    .id(("crew-nav", i))
                    .absolute()
                    .left(px(cx0 + 1.0))
                    .top(px(1.))
                    .w(px(cw))
                    .h(px(26.))
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .pl(px((CELL - 15.0) / 2.0))
                    .gap(px(5.))
                    .cursor_pointer()
                    .aria_label(label)
                    .aria_selected(i == on_i && !off)
                    .text_size(px(12.))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(col)
                    .child(nav_mark(icon, if icon.is_empty() && lit <= 0.5 { c(pal.fg) } else { col }))
                    .when(lit > 0.02, |d| d.child(div().flex_none().opacity(lit).child(label)))
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        let now = Instant::now();
                        let n = &mut this.crew.nav;
                        let was = n.hover;
                        if *on {
                            n.hover = Some(i);
                        } else if n.hover == Some(i) {
                            n.hover = None;
                        }
                        let shows = |h: Option<usize>| h.is_some_and(|h| h != n.on);
                        if shows(was) != shows(n.hover) {
                            let v = crate::motion::ease_between(n.veil.0, if shows(was) { 1.0 } else { 0.0 }, n.veil.1, now, SLIDE);
                            n.veil = (v, Some(now));
                        }
                        if *on {
                            // Coming in from outside it appears in place; between icons it slides.
                            n.from = if n.veil.0 > 0.05 { n.at } else { cells_at(i, n.on) };
                            n.slid = Some(now);
                        }
                        cx.notify();
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.nav_go(i, cx)))
                    .test_support(),
            );
        }
        // Where cell `i` rests, near enough to start a slide from (the open item's name aside).
        fn cells_at(i: usize, on: usize) -> (f32, f32) {
            (i as f32 * CELL + if i > on { 50.0 } else { 0.0 }, CELL)
        }
        row.into_any_element()
    }

    /// Back and forward through the chats opened, left of the sidebar button.
    fn crew_steps(&self, right: f32, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let step = |id: &'static str, icon: &'static str, label: &'static str, live: bool| round(id, icon, label, pal).when(!live, |d| d.opacity(0.35));
        div()
            .absolute()
            .top(px(7.))
            .left(px(right - 92.0))
            .flex()
            .child(step("crew-back", "arrow-left", "Back", !self.crew.back.is_empty()).on_click(cx.listener(|this, _, _, cx| this.crew_step(true, cx))).test_support())
            .child(step("crew-fwd", "arrow-right", "Forward", !self.crew.fwd.is_empty()).on_click(cx.listener(|this, _, _, cx| this.crew_step(false, cx))).test_support())
            .into_any_element()
    }

    fn crew_step(&mut self, back: bool, cx: &mut Context<Self>) {
        let k = &mut self.crew;
        let Some(to) = (if back { k.back.pop() } else { k.fwd.pop() }) else { return };
        if let Some(l) = k.last.replace(to.clone()) {
            (if back { &mut k.fwd } else { &mut k.back }).push(l);
        }
        self.settings = None;
        self.open_thread(to);
        cx.notify();
    }

    /// The toolbar's row over the sidebar.
    pub(super) fn crew_bar(&mut self, side: Rect, lights: bool, now: Instant, still: bool, pal: &'static Palette, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let nav = self.crew_nav(if lights { 88.0 } else { 8.0 }, now, still, pal, window, cx);
        let mut v = vec![nav];
        // Beside the Mac's lights there is no room for them.
        if !lights {
            v.push(self.crew_steps(side.right(), pal, cx));
        }
        v
    }

    /// How a bunny looks from its chats, and the disc that says so. `i` is its place in the crew.
    pub(super) fn crew_mood(&self, i: usize, k: &Bunny, on: bool, size: f32, now: u64) -> (Face, Option<Stateful<Div>>) {
        let unread = k.chats.iter().filter(|t| t.unread).count();
        let newest = k.chats.first().copied();
        // One in the middle of its work waits for your yes: that comes before the work itself.
        let waits = k.chats.iter().any(|t| t.busy && t.asking);
        let busy = !waits && k.chats.iter().any(|t| t.busy);
        let failed = newest.is_some_and(|t| t.failed.is_some());
        let asking = waits || newest.is_some_and(|t| t.asking);
        let fresh = newest.is_some_and(|t| now.saturating_sub(t.updated) < 4 * 3_600_000);
        let face = if waits {
            Face::Curious
        } else if busy {
            Face::Work
        } else if failed {
            Face::Oops
        } else if asking {
            Face::Curious
        } else if unread > 0 {
            Face::Talk
        } else if newest.is_some_and(|t| now.saturating_sub(t.updated) > 24 * 3_600_000) {
            Face::Sleepy
        } else if on || newest.is_none() {
            Face::Calm
        } else {
            Face::Happy
        };
        let disc = |col: u32, label: String| {
            let col = c(Rgb::hex(col));
            div().id(("bunny-state", i)).size(px(size)).flex_none().flex().items_center().justify_center().rounded_full().bg(col).shadow(vec![BoxShadow { color: col.opacity(0.45), offset: point(px(0.), px(0.)), blur_radius: px(8.), spread_radius: px(0.), inset: false }]).aria_label(label)
        };
        let dot = c(Rgb::hex(0x0b0b0b));
        let state = if unread > 0 && !waits {
            Some(disc(0xff6b6b, format!("{unread} unread")).font_family(PIXEL).text_size(px(size * 0.62)).text_color(dot).child(unread.min(9).to_string()))
        } else if failed && !waits {
            Some(disc(0xff6b6b, "Failed".into()).child(glyph("x", size * 0.62, dot)))
        } else if busy {
            Some(disc(0x7aa5ff, "Working".into()).child(glyph("refresh-cw", size * 0.62, dot)))
        } else if asking {
            Some(disc(0xffb347, "Asks you something".into()).font_family(PIXEL).text_size(px(size * 0.62)).text_color(dot).child("?"))
        } else if fresh && !on {
            Some(disc(0x7be495, "Done".into()).child(glyph("check", size * 0.62, dot)))
        } else {
            None
        };
        (face, state)
    }

    /// The crew itself: a heading with its buttons, then each bunny and the open one's chats.
    #[inline(never)]
    pub(super) fn crew_list(&self, w: f32, h: f32, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (fg, fg3) = (c(pal.fg), c(pal.fg3));
        let now = backspace_core::chat::now_ms();
        let btn = |id: &'static str, icon: &'static str, label: &'static str| round(id, icon, label, pal);
        let head = div()
            .h(px(36.))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(5.))
            .pl(px(4.))
            .font_family(PIXEL)
            .text_size(px(14.))
            .text_color(c(pal.fg2))
            .child(self.crew_switch(pal, cx))
            .child(div().flex_1())
            .child(self.tipped("crew-search", btn("crew-search", "search", "Search chats"), "Search chats", Side::Below, pal, cx).on_click(cx.listener(|this, _, window, cx| this.open_spotlight(window, cx))).test_support())
            .child(self.tipped("crew-hire", btn("crew-hire", "folder-plus", "New project, with its own bunny"), "New project, with its own bunny", Side::Below, pal, cx).on_click(cx.listener(|this, _, window, cx| this.crew_hire(window, cx))).test_support())
            .child(self.tipped("crew-chat", btn("crew-chat", "message-square-plus", "New chat"), "New chat", Side::Below, pal, cx).on_click(cx.listener(|this, _, window, cx| {
                this.settings = None;
                this.new_thread(window, cx);
            })).test_support());
        let mut list = div().id("crew-list").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(4.)).pb(px(8.));
        match &self.threads {
            Threads::Loading => list = list.child(div().p(px(8.)).text_size(px(12.5)).text_color(fg3).child("Waking the crew\u{2026}")),
            Threads::Error(e) => list = list.child(div().p(px(8.)).text_size(px(12.5)).text_color(c(pal.bad)).child(format!("Chats could not load: {e}"))),
            Threads::Ready(_) => {}
        }
        let here = self.bunny_now().map(|k| k.key).filter(|_| !self.crew_hiring());
        let mut row = 0usize;
        for (i, k) in self.crew_shown().into_iter().enumerate() {
            let on = here.as_deref() == Some(k.key.as_str());
            if self.crew_rests(&k, on, now) {
                continue;
            }
            let (face, state) = self.crew_mood(i, &k, on, 16., now);
            let unread = k.chats.iter().filter(|t| t.unread).count();
            let newest = k.chats.first().copied();
            let says = newest.map_or_else(|| "Nothing yet. Say hello.".to_string(), |t| if t.preview.trim().is_empty() { t.title.clone() } else { t.preview.lines().find(|l| !l.trim().is_empty()).unwrap_or("").to_string() });
            let folded = self.crew.folded.contains(&k.key);
            let asks = k.chats.iter().find(|t| Now::of(t, now) == Some(Now::Asks)).map(|t| t.id.clone());
            let (key, first, folder) = (k.key.clone(), newest.map(|t| t.id.clone()), k.folder.clone());
            // A closed bunny with more chats than the one it shows is the top of a stack: their cards'
            // edges peek out under it, each fainter than the last (Charles, 27 Dec).
            let under = if on && !folded { 0 } else { k.chats.len().saturating_sub(1).min(2) };
            let tone = |a: f32| super::thread::mix(pal.frame, pal.fg, a);
            let edge = |n: usize| {
                let (inset, rim, a) = [(9.0, 0.24, 0.15), (19.0, 0.15, 0.09)][n];
                div()
                    .absolute()
                    .left(px(inset))
                    .right(px(inset))
                    .top(px(20.))
                    .h(px(36. + PEEK * (n + 1) as f32))
                    .rounded_b(px(12.))
                    .border_1()
                    .border_color(tone(rim))
                    .bg(linear_gradient(180., linear_color_stop(tone(a), 0.6), linear_color_stop(tone(a * 0.3), 1.)))
            };
            list = list.child(
                div().relative().flex_none().pb(px(PEEK * under as f32)).children((0..under).rev().map(edge)).child(div()
                    .id(("bunny", i))
                    .h(px(56.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(11.))
                    .pr(px(12.))
                    .rounded(px(13.))
                    .border_1()
                    .border_color(if under > 0 { tone(0.12) } else if on { ca(pal.fg, 0.07) } else { gpui_kit::transparent_black() })
                    .when(under > 0, |d| d.bg(linear_gradient(180., linear_color_stop(tone(0.035), 0.), linear_color_stop(tone(0.07), 1.))))
                    .when(on, |d| d.bg(linear_gradient(90., linear_color_stop(ca(pal.fg, 0.02), 0.), linear_color_stop(ca(pal.fg, 0.05), 1.))))
                    .when(!on, |d| d.hover(|d| d.bg(if under > 0 { tone(0.09) } else { ca(pal.fg, 0.035) })))
                    .overflow_hidden()
                    .cursor_pointer()
                    .aria_label(format!("{}, {says}", k.name))
                    .aria_selected(on)
                    .child(img(art(k.coat, face, true)).size(px(56.)).flex_none().rounded_tl(px(12.)).rounded_bl(px(12.)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .child(div().min_w_0().truncate().font_family(PIXEL).text_size(px(14.)).line_height(px(18.)).text_color(if on { fg } else { c(pal.fg2) }).child(k.name.to_uppercase()))
                                    .children(state)
                                    .child(div().ml_auto().flex_none().text_size(px(12.5)).text_color(fg3).child(newest.map_or_else(String::new, |t| ago(t.updated, now)))),
                            )
                            .child(div().truncate().text_size(px(13.)).line_height(px(18.)).text_color(if on || unread > 0 { fg } else { fg3 }).child(says)),
                    )
                    .when_some(asks, |d, id| d.on_hover(cx.listener(move |this, h: &bool, window, cx| this.ask_hover(id.clone(), *h, window, cx))))
                    .when_some(newest, |d, t| d.on_drag(super::sidechat::ChatDrag::new(t), super::sidechat::drag_chip(k.coat, pal, cx)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.settings = None;
                        let paged = this.paged();
                        this.usage_page = false;
                        this.section = 0;
                        if on && this.open.is_some() && !paged {
                            if !this.crew.folded.remove(&key) {
                                this.crew.folded.insert(key.clone());
                            }
                        } else if let Some(id) = first.clone() {
                            this.crew.folded.remove(&key);
                            this.open_thread(id);
                        } else {
                            this.crew.cur = Some(key.clone());
                            this.start.folder = folder.clone();
                            this.crew_new_chat(window, cx);
                        }
                        cx.notify();
                    }))
                    .test_support()),
            );
            if !on || folded || k.chats.is_empty() {
                continue;
            }
            let all = self.crew.all.contains(&k.key);
            let more = k.chats.len() > NESTED;
            let mut nest = div().relative().flex().flex_col().flex_none().gap(px(5.)).pl(px(50.)).pb(px(2.)).child(div().absolute().left(px(26.)).top(px(-1.)).w(px(14.)).h(px(15.)).border_l_2().border_b_2().border_color(ca(pal.fg, 0.16)).rounded_bl(px(6.)));
            for t in Self::main_first(&k.chats).into_iter().take(if all { usize::MAX } else { NESTED }) {
                let open = self.open.as_deref() == Some(t.id.as_str());
                let (id, menu, over) = (t.id.clone(), t.id.clone(), t.id.clone());
                let waits = matches!(Now::of(t, now), Some(Now::Asks | Now::Failed | Now::Finished));
                nest = nest.child(
                    div()
                        .id(("bunny-chat", row))
                        .h(px(27.))
                        .flex()
                        .items_center()
                        .gap(px(7.))
                        .pl(px(8.))
                        .pr(px(11.))
                        .rounded_full()
                        .border_1()
                        .border_color(ca(pal.fg, if open { 0.12 } else { 0.05 }))
                        .bg(ca(pal.fg, if open { 0.05 } else { 0.015 }))
                        .hover(|d| d.bg(ca(pal.fg, 0.07)))
                        .cursor_pointer()
                        .text_size(px(12.5))
                        .text_color(if open || t.unread { fg } else { c(pal.fg2) })
                        .aria_label(t.title.clone())
                        .aria_selected(open)
                        .child(self.crew_logo(&t.route, pal))
                        .child(div().flex_1().min_w_0().truncate().child(t.title.clone()))
                        .when(t.unread, |d| d.child(div().size(px(6.)).flex_none().rounded_full().bg(c(Rgb::hex(0xff6b6b)))))
                        .child(div().flex_none().text_size(px(12.)).text_color(fg3).child(if t.busy && t.asking { "asks".into() } else if t.busy { "working".into() } else { ago(t.updated, now) }))
                        .when(waits, |d| d.on_hover(cx.listener(move |this, h: &bool, window, cx| this.ask_hover(over.clone(), *h, window, cx))))
                        .on_drag(super::sidechat::ChatDrag::new(t), super::sidechat::drag_chip(k.coat, pal, cx))
                        .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, _, cx| this.open_stream_menu(menu.clone(), ev.position, cx)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings = None;
                            this.section = 0;
                            this.open_thread(id.clone());
                            cx.notify();
                        }))
                        .test_support(),
                );
                row += 1;
            }
            if more {
                let key = k.key.clone();
                nest = nest.child(
                    div()
                        .id(("bunny-all", i))
                        .h(px(27.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(6.))
                        .rounded_full()
                        .cursor_pointer()
                        .hover(|d| d.bg(ca(pal.fg, 0.04)))
                        .text_size(px(12.5))
                        .text_color(fg3)
                        .child(glyph(if all { "chevron-up" } else { "chevron-down" }, 13., fg3))
                        .child(if all { "Show fewer".to_string() } else { format!("Show all {}", k.chats.len()) })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if !this.crew.all.remove(&key) {
                                this.crew.all.insert(key.clone());
                            }
                            cx.notify();
                        }))
                        .test_support(),
                );
            }
            list = list.child(nest);
        }
        // Short windows give Now fewer rows, so some of the list is always there.
        let rows = (((h - 440.0) / 62.0).floor().clamp(3.0, 6.0)) as usize;
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(head)
            .child(self.crew_pill(w - 12.0, here.as_deref(), pal, cx))
            .children(self.crew_now(rows, pal, cx))
            .child(list.test_support())
            .child(self.crew_rest(h >= 700.0, here.as_deref(), pal, cx))
            .into_any_element()
    }

    pub(super) fn crew_logo(&self, r: &backspace_core::chat::Route, pal: &'static Palette) -> AnyElement {
        match logos::route_mark(&r.provider, r.model.as_deref()).and_then(|n| logos::image(n, &pal.fg.to_hex())) {
            Some(m) => img(m).size(px(14.)).flex_none().into_any_element(),
            None => glyph("message-square", 13., c(pal.fg3)).into_any_element(),
        }
    }

    /// A new chat with the bunny on duty, in its folder.
    pub(super) fn crew_new_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (key, folder) = self.bunny_now().map_or((None, None), |k| (Some(k.key), k.folder));
        self.settings = None;
        self.new_thread(window, cx);
        self.crew.cur = key;
        self.start.folder = folder;
        self.start.folder_forced = true;
        self.crew.auto = false;
        cx.notify();
    }

    // ---- the tabs and the notch --------------------------------------------------------------

    /// The switch before the first tab: the open chat as a chat, or as its canvas (Charles, 27 Dec).
    /// It keeps its place, dimmed, where there is no canvas (a side stream, a new chat, a page).
    pub(super) fn crew_view(&self, can: bool, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        const CELL: f32 = (VIEW_W - 4.0) / 2.0;
        let canvas = can && self.board.canvas && self.open.as_deref() == Some(self.board.thread.as_str());
        let says = match (can, canvas) {
            (false, _) => "No canvas here",
            (_, true) => "Canvas view. Click for the chat",
            _ => "Chat view. Click for the canvas",
        };
        let at = move |v: bool| if v { CELL } else { 0.0 };
        let knob = div().absolute().top_0().left(px(at(canvas))).w(px(CELL)).h_full().rounded_full().bg(c(if pal.panel.0 < 0x80 { Rgb::hex(0xf4f4f5) } else { Rgb::hex(0x161616) }));
        let slid = self.crew.flip.is_some_and(|t| t.elapsed() < Duration::from_millis(260)) && !cx.reduce_motion();
        let knob = if slid {
            knob.with_animation(("view-knob", canvas as usize), Animation::new(Duration::from_millis(220)).with_easing(gpui::ease_out_quint()), move |d, t| d.left(px(at(!canvas) + (at(canvas) - at(!canvas)) * t))).into_any_element()
        } else {
            knob.into_any_element()
        };
        let icon = |name: &'static str, on: bool| div().relative().w(px(CELL)).h_full().flex().items_center().justify_center().child(glyph(name, 14., if on { c(if pal.panel.0 < 0x80 { Rgb::hex(0x111111) } else { Rgb::hex(0xffffff) }) } else { c(pal.fg3) }));
        let sw = div()
            .id("view-switch")
            .w(px(VIEW_W))
            .h(px(27.))
            .p(px(1.))
            .rounded_full()
            .border_1()
            .border_color(ca(pal.fg, 0.07))
            .bg(ca(pal.fg, 0.04))
            .occlude()
            .aria_label(says)
            .aria_selected(canvas)
            .child(div().relative().size_full().flex().child(knob).child(icon("message-square", !canvas)).child(icon("workflow", canvas)))
            .when(!can, |d| d.opacity(0.35));
        self.tipped("view-switch", sw, says, Side::Below, pal, cx)
            .when(can, |d| {
                d.cursor_pointer().on_click(cx.listener(move |this, _, _, cx| {
                    this.crew.flip = Some(Instant::now());
                    this.set_stream_view(!canvas as u8, cx);
                }))
            })
            .test_support()
            .into_any_element()
    }

    /// The bunny's chats as pills over the card, then + for another. A right click on + asks a
    /// side question off the open chat, as + does in the other looks.
    #[inline(never)]
    pub(super) fn crew_tabs(&self, r: Rect, pal: &'static Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        const GAP: f32 = 6.0;
        let (fg, fg3) = (c(pal.fg), c(pal.fg3));
        let fits = (((r.w - 34.0) / (118.0 + GAP)).floor().max(2.0) as usize).min(6);
        let bunny = self.bunny_now();
        // A project not started yet has no other chats to show.
        let chats = bunny.as_ref().filter(|_| !self.crew_hiring()).map(|k| Self::main_first(&k.chats)).unwrap_or_default();
        let fresh = self.open.is_none();
        let room = if fresh { fits.saturating_sub(1) } else { fits };
        let mut shown: Vec<&ThreadInfo> = chats.iter().copied().take(room.min(4)).collect();
        if let Some(o) = chats.iter().find(|t| self.open.as_deref() == Some(t.id.as_str())).filter(|o| !shown.iter().any(|t| t.id == o.id)) {
            shown.pop();
            shown.push(o);
        }
        // The main chat, then oldest first, so a tab keeps its place as chats get busy.
        if let Some((_, rest)) = shown.split_first_mut() {
            rest.sort_by_key(|t| t.created);
        }
        let n = (shown.len() + fresh as usize).max(1);
        let w = ((r.w - 34.0) / n as f32 - GAP).clamp(60.0, 164.0);
        let pill = |id: (&'static str, usize), on: bool| {
            div()
                .id(id)
                .w(px(w))
                .h(px(27.))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(7.))
                .px(px(9.))
                .rounded_full()
                .border_1()
                .border_color(ca(pal.fg, if on { 0.12 } else { 0.05 }))
                .when(on, |d| d.bg(linear_gradient(180., linear_color_stop(ca(pal.fg, 0.05), 0.), linear_color_stop(ca(pal.fg, 0.11), 1.))))
                .when(!on, |d| d.hover(|d| d.bg(ca(pal.fg, 0.05))))
                .occlude()
                .cursor_pointer()
                .text_size(px(12.5))
                .text_color(if on { fg } else { fg3 })
                .aria_selected(on)
        };
        let mut row = abs(r).id("tabs").flex().items_center().gap(px(GAP));
        for (i, t) in shown.into_iter().enumerate() {
            let on = !self.paged() && self.open.as_deref() == Some(t.id.as_str());
            let (id, menu) = (t.id.clone(), t.id.clone());
            row = row.child(
                pill(("tab", i), on)
                    .aria_label(t.title.clone())
                    .child(self.crew_logo(&t.route, pal))
                    .child(div().flex_1().min_w_0().truncate().child(t.title.clone()))
                    .when(t.busy, |d| d.child(div().size(px(7.)).flex_none().rounded_full().bg(c(Rgb::hex(0x7aa5ff)))))
                    .when(t.unread && !t.busy, |d| d.child(div().size(px(7.)).flex_none().rounded_full().bg(c(Rgb::hex(0xff6b6b)))))
                    .on_drag(super::sidechat::ChatDrag::new(t), super::sidechat::drag_chip(bunny.as_ref().map_or(0, |k| k.coat), pal, cx))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, _, cx| this.open_stream_menu(menu.clone(), ev.position, cx)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        // From a page, the crew's list comes back with the chat.
                        this.section = 0;
                        this.open_thread(id.clone());
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        if fresh {
            row = row.child(pill(("tab", 99), !self.plain()).aria_label("New chat").child(glyph(if self.crew_hiring() { "folder-plus" } else { "sparkles" }, 13., fg3)).child(if self.crew_hiring() { "New project" } else { "New chat" }).test_support());
        }
        let mut add = round("tab-add", "plus", "New chat with this bunny", pal)
            .relative()
            .bg(ca(pal.fg, 0.07))
            .on_mouse_down(MouseButton::Right, cx.listener(|this, _, window, cx| {
                if this.open.is_some() {
                    this.open_side_win(window, cx);
                    cx.notify();
                }
            }))
            .on_click(cx.listener(|this, _, window, cx| {
                if this.side_win {
                    this.side_win = false;
                    cx.notify();
                } else {
                    this.crew_new_chat(window, cx);
                }
            }));
        if self.side_win {
            add = add.child(deferred(div().absolute().top(px(32.)).left(px(-8.)).child(self.side_window(pal, cx))).with_priority(3));
            row.child(add.test_support())
        } else {
            row.child(self.tipped("tab-add", add, "New chat. Right click: a side question", Side::Below, pal, cx).test_support())
        }
    }

    /// The one button at the notch's end: the side panel over a chat, your picture on a new one.
    #[inline(never)]
    pub(super) fn crew_tool(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        if self.open.is_some() {
            let on = self.crew.dock.open;
            let label = if on { "Close the side panel" } else { "Side panel: a chat, terminal, changes, browser" };
            let b = round("side-panel", self.dock_icon(), label, pal).when(on, |d| d.bg(ca(pal.fg, 0.16))).on_click(cx.listener(move |this, _, window, cx| {
                if on {
                    this.dock_shut();
                } else {
                    this.dock_open(None, None, window, cx);
                }
                cx.notify();
            }));
            return self.tipped("side-panel", b, label, Side::Below, pal, cx).test_support().into_any_element();
        }
        if self.stream_bg.is_none() {
            let b = round("own-bg", "image", "Your own background", pal).on_click(cx.listener(|this, _, _, cx| this.pick_stream_bg(cx)));
            return self.tipped("own-bg", b, "Your own picture or GIF behind this page", Side::Below, pal, cx).test_support().into_any_element();
        }
        let dim = super::backdrop::dim_alpha(&Prefs::load());
        let mut m: Vec<super::pagekit::Choice> = vec![("Change the picture".into(), String::new(), false), ("Remove it".into(), String::new(), false), (String::new(), "On a new chat".into(), false)];
        m.extend([("Bright", 0), ("Softer", 1), ("Dark", 2)].map(|(n, i)| (n.into(), String::new(), super::backdrop::DIMS[i].1 == dim)));
        m.push((String::new(), "In a chat".into(), false));
        m.extend([("Faint", false), ("Hidden", true)].map(|(n, off)| (n.into(), String::new(), off == self.crew.bg_off)));
        self.drop_pill("own-bg", "image", String::new(), String::new(), m, |this, i, cx| match i {
            0 => this.pick_stream_bg(cx),
            1 => this.set_stream_bg(None, cx),
            3..=5 => {
                let mut p = Prefs::load();
                p.stream_dim = Some(super::backdrop::DIMS[i - 3].0.into());
                p.save();
            }
            _ => this.set_bg_off(i == 8),
        }, pal, cx)
    }

    /// Whether your picture goes under a chat too, much darker, or not at all.
    pub(super) fn set_bg_off(&mut self, off: bool) {
        self.crew.bg_off = off;
        let mut p = Prefs::load();
        p.stream_bg_hidden = off;
        p.save();
    }

    /// The notch the card's top hangs over the reading column: where it runs, the bunny's folder,
    /// and what is left of the subscriptions. The panes' buttons are drawn over its right end.
    pub(super) fn crew_notch(&self, w: f32, pal: &'static Palette) -> AnyElement {
        let (fg2, fg3) = (c(pal.fg2), c(pal.fg3));
        let item = |icon: &'static str, text: String| div().flex().flex_none().items_center().gap(px(6.)).child(mark(icon, 13., ca(pal.fg3, 0.7))).child(text);
        let folder = self.thread.as_ref().map_or_else(|| self.start.folder.clone(), |t| t.project.clone()).filter(|p| self.crew.home.as_ref() != Some(p)).map_or_else(|| "Workspace".to_string(), |p| leaf(&p));
        let machine = if self.thread.is_none() && self.start.machine > 0 { self.start.machines.get(self.start.machine - 1).map_or_else(String::new, |m| m.name.clone()) } else { "This machine".into() };
        let fresh = self.open.is_none();
        let col = self.notch_w(w);
        let mut left = div().id("crew-usage").flex().items_center().gap(px(10.)).mr(px(TOOLS_ROOM));
        if fresh || col > 560.0 {
            let now = backspace_core::chat::now_ms() / 1000;
            for (name, pct, resets) in self.usage_left().into_iter().take(2) {
                // When the window starts over, as in the reference; the account's name when that is not known.
                let m = resets.saturating_sub(now) / 60;
                let note = match m {
                    0 => name.clone(),
                    1..=59 => format!("{m}m"),
                    60..=2879 => format!("{}h {}m", m / 60, m % 60),
                    _ => format!("{}d", m / 1440),
                };
                let tone = if pct < 20 { c(pal.bad) } else { c(Rgb::hex(0xe8835f)) };
                let bat = div().relative().w(px(15.)).h(px(9.)).flex_none().rounded(px(3.)).border_1().border_color(ca(pal.fg3, 0.6)).p(px(1.)).child(div().h_full().w(relative(pct.min(100) as f32 / 100.0)).rounded(px(1.)).bg(tone));
                left = left.child(div().id(SharedString::from(format!("left-{name}"))).flex().items_center().gap(px(6.)).aria_label(format!("{name}, {pct}% left")).child(bat).child(div().text_color(fg2).child(format!("{pct}%"))).child(note));
            }
        }
        div()
            .size_full()
            .flex()
            .justify_center()
            .child(
                div()
                    .id("crew-notch")
                    .w(px(col))
                    .h(px(32.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .px(px(13.))
                    .rounded_b(px(13.))
                    .bg(c(pal.frame))
                    .border_b_1()
                    .border_l_1()
                    .border_r_1()
                    .border_color(ca(pal.fg, 0.05))
                    .text_size(px(12.5))
                    .text_color(fg3)
                    .font_features(tnum())
                    .when(!fresh, |d| d.child(item("bs/screen.svg", machine)).child(item("bs/dir.svg", folder)))
                    .child(div().flex_1())
                    .child(left),
            )
            .into_any_element()
    }

    /// The bunny's name, tiled on a slant and all but gone, in the card's two top corners.
    pub(super) fn crew_ghost(&self, w: f32, pal: &'static Palette) -> AnyElement {
        let name = if self.crew_hiring() { self.start.folder.as_deref().map_or_else(|| "NEW".into(), |p| leaf(p).to_uppercase()) } else { self.bunny_now().map_or_else(String::new, |k| k.name.to_uppercase()) };
        let [a, b] = ghost(&name, &pal.fg.to_hex());
        let pic = |i: Arc<Image>| img(i).size(px(260.));
        div()
            .absolute()
            .top_0()
            .left_0()
            .w(px(w))
            .h(px(260.))
            .overflow_hidden()
            .child(div().absolute().top_0().left_0().child(pic(a)))
            .child(div().absolute().top_0().right_0().child(pic(b)))
            .into_any_element()
    }

    // ---- the chat ----------------------------------------------------------------------------

    /// The open stream's bunny, by what its last reply is doing.
    fn crew_face(&self, t: &Thread, cx: &App) -> Face {
        use backspace_core::chat::Status as S;
        let now = backspace_core::chat::now_ms();
        if self.crew.pet.is_some_and(|p| p.elapsed() < Duration::from_millis(1600)) {
            return Face::Happy;
        }
        let last = t.messages.last();
        let info = match &self.threads {
            Threads::Ready(v) => v.iter().find(|x| x.id == t.id),
            _ => None,
        };
        match last.map(|m| m.status) {
            Some(S::Streaming) if info.is_some_and(|i| i.asking) => Face::Curious,
            Some(S::Streaming) => {
                let m = last.expect("matched");
                let tool = m.acts.iter().any(|a| a.end.is_none());
                // Its mouth moves while words arrive.
                if tool || m.text.is_empty() {
                    Face::Work
                } else if (now / 170) % 2 == 0 {
                    Face::Talk
                } else {
                    Face::Calm
                }
            }
            Some(S::Sending) => Face::Curious,
            Some(S::Error) => Face::Oops,
            _ if self.composer.as_ref().is_some_and(|(st, _)| !st.read(cx).value().trim().is_empty()) => Face::Curious,
            _ if info.is_some_and(|i| i.asking) => Face::Curious,
            _ if last.is_some_and(|m| m.done_at > 0 && now.saturating_sub(m.done_at) < 20_000) => Face::Happy,
            _ if now.saturating_sub(t.updated) > 24 * 3_600_000 => Face::Sleepy,
            _ => Face::Calm,
        }
    }

    /// The big bunny, sitting on the chat box at the right. It ducks behind the box while you read
    /// further up, so it never covers a message, and a click on it is a stroke.
    #[inline(never)]
    pub(super) fn crew_bunny(&self, t: &Thread, up: bool, cx: &mut Context<Self>) -> AnyElement {
        let coat = self.bunny_now().map_or(0, |k| k.coat);
        let face = self.crew_face(t, cx);
        self.crew_sitter(coat, face, format!("bunny:{}:{up}", t.id), up, cx)
    }

    fn crew_sitter(&self, coat: usize, face: Face, key: String, up: bool, cx: &mut Context<Self>) -> AnyElement {
        let shut = face == Face::Calm && self.crew.blink;
        // Both faces are always there, so the first blink does not flash while its art decodes.
        let pic = |f: Face, on: bool| img(art(coat, f, false)).absolute().inset_0().size(px(BUNNY)).when(!on, |d| d.opacity(0.));
        div()
            .id("crew-bunny")
            .w(px(BUNNY))
            .h(px(BUNNY))
            .overflow_hidden()
            .aria_label("Your bunny")
            .child(
                div()
                    .relative()
                    .size(px(BUNNY))
                    .child(pic(face, !shut))
                    .child(pic(Face::Blink, shut))
                    .with_animation(SharedString::from(key), super::motion::spring(super::motion::FOLD), move |d, k| d.top(px(BUNNY * if up { 1.0 - k } else { k.min(1.0) }))),
            )
            .when(up, |d| {
                d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                    this.crew.pet = Some(Instant::now());
                    cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                        cx.background_executor().timer(Duration::from_millis(1650)).await;
                        let _ = this.update(cx, |_, cx| cx.notify());
                    })
                    .detach();
                    cx.notify();
                }))
            })
            .test_support()
            .into_any_element()
    }

    /// The strip on the box naming the message this one answers.
    fn crew_quote(&self, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let q = self.crew.quote.clone()?;
        let bunny = self.bunny_now()?;
        Some(
            div()
                .id("crew-quote")
                .mx(relative(0.07))
                .h(px(31.))
                .flex()
                .items_center()
                .gap(px(8.))
                .pl(px(12.))
                .pr(px(5.))
                .rounded_t(px(13.))
                .bg(c(Rgb::hex(if pal.panel.0 < 0x80 { 0x121212 } else { 0xf1f1f3 })))
                .border_1()
                .border_b_0()
                .border_color(ca(pal.fg, 0.08))
                .text_size(px(12.5))
                .text_color(c(pal.fg3))
                .child(glyph("corner-up-left", 13., c(pal.fg3)))
                .child(div().flex_none().font_weight(FontWeight::MEDIUM).text_color(c(Rgb::hex(SCARF[bunny.coat]))).child(bunny.name))
                .child(div().flex_1().min_w_0().truncate().child(q.text))
                .child(round("crew-unquote", "x", "Stop replying to it", pal).size(px(22.)).bg(ca(pal.fg, 0.08)).on_click(cx.listener(|this, _, _, cx| {
                    this.crew.quote = None;
                    cx.notify();
                })).test_support())
                .test_support()
                .into_any_element(),
        )
    }

    /// Answer message `id`: the strip shows it, and the next send carries it.
    pub(super) fn crew_reply_to(&mut self, thread: &str, id: &str, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.crew.quote = Some(Quote { thread: thread.into(), id: id.into(), text: text.split_whitespace().take(40).collect::<Vec<_>>().join(" ") });
        if let Some((st, _)) = &self.composer {
            st.clone().update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }

    /// The box, standing on the window's bottom edge: the queue and the reply strip on top, then
    /// the words and one row of controls.
    #[inline(never)]
    pub(super) fn crew_shell(&self, t: &Thread, inner: Stateful<Div>, pal: &'static Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("composer")
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .max_w(px(thread::REPLY_W))
            .mx_auto()
            .aria_label(format!("Message {}", self.bunny_now().map_or_else(String::new, |k| k.name)))
            .children(self.queue_slip(t, pal, cx))
            .children(self.crew_quote(pal, cx))
            .child(inner.test_support())
    }

    /// What goes in the box: `row` is the controls under the words.
    pub(super) fn crew_box(&self, editor: Stateful<Div>, row: Div, plan: bool, pal: &'static Palette) -> Stateful<Div> {
        div()
            .id("composer-panel")
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.))
            .min_h(px(96.))
            .px(px(14.))
            .pt(px(13.))
            .pb(px(11.))
            .rounded_t(px(15.))
            .bg(c(if pal.panel.0 < 0x80 { pal.card } else { pal.panel }))
            .border_1()
            .border_b_0()
            .border_color(if plan { c(pal.accent) } else { ca(pal.fg, 0.08) })
            .child(editor)
            .child(row)
    }

    /// Your initial, for the corner of your bubbles and the sidebar's foot.
    pub(super) fn crew_you(&self, size: f32) -> Div {
        let user = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "You".into());
        let l = user.chars().next().map(|x| x.to_uppercase().to_string()).unwrap_or_default();
        div().size(px(size)).flex_none().flex().items_center().justify_center().rounded_full().bg(c(Rgb::hex(0xf2f2f2))).font_family(PIXEL).text_size(px(size * 0.5)).text_color(c(Rgb::hex(0x0b0b0b))).child(l)
    }
}

/// The send button's blue face and glow.
pub(super) fn send_face(d: Stateful<Div>) -> Stateful<Div> {
    let glow = BoxShadow { color: c(Rgb::hex(0x5b86f5)).opacity(0.35), offset: point(px(0.), px(2.)), blur_radius: px(12.), spread_radius: px(0.), inset: false };
    d.size(px(30.)).rounded_full().bg(linear_gradient(180., linear_color_stop(c(Rgb::hex(0x9dbaff)), 0.), linear_color_stop(c(Rgb::hex(0x5b86f5)), 1.))).shadow(vec![glow])
}

/// The grey + at the start of a box's controls.
pub(super) fn add_face(d: Stateful<Div>) -> Stateful<Div> {
    d.size(px(26.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .bg(linear_gradient(180., linear_color_stop(c(Rgb::hex(0xb9b9bc)), 0.), linear_color_stop(c(Rgb::hex(0x8a8a8e)), 1.)))
        .border_2()
        .border_color(ca(Rgb::hex(0x000000), 0.35))
        .cursor_pointer()
        .pressed()
        .child(glyph("plus", 14., c(Rgb::hex(0x141414))))
}

/// A bubble's face: a bunny's words, or yours.
pub(super) fn bubble(d: Div, mine: bool, pal: &'static Palette) -> Div {
    let dark = pal.panel.0 < 0x80;
    let fill = match (dark, mine) {
        (true, true) => 0x1b1b1b,
        (true, false) => 0x171717,
        (false, true) => 0xe9e9ec,
        (false, false) => 0xf4f4f6,
    };
    let d = d.px(px(16.)).py(px(11.)).rounded(px(14.)).bg(c(Rgb::hex(fill))).border_1().border_color(ca(pal.fg, 0.035));
    if mine { d.pr(px(28.)) } else { d.rounded_bl(px(4.)) }
}

/// The room the last reply keeps, so the big bunny sits beside it and not on the message above.
pub(super) const fn ledge() -> f32 {
    LEDGE
}

/// The finished steps' marks before their line: one per kind, three at most.
pub(super) fn step_marks(kinds: &[&'static str], pal: &'static Palette) -> Div {
    let mut seen: Vec<&'static str> = Vec::new();
    for k in kinds {
        let icon = match *k {
            "run" => "bs/shell.svg",
            "agent" => "bs/talk.svg",
            "edit" | "read" => "bs/page.svg",
            _ => "bs/turn.svg",
        };
        if !seen.contains(&icon) {
            seen.push(icon);
        }
    }
    div().flex().flex_none().gap(px(3.)).children(seen.into_iter().take(3).map(|i| mark(i, 15., ca(pal.fg3, 0.75))))
}

/// `name` tiled on a slant, fading out from the top left corner and from the top right one. Letters are 5 by 5
/// pixels, drawn as squares: an SVG cannot reach the bundled fonts.
fn ghost(name: &str, ink: &str) -> [Arc<Image>; 2] {
    static LAST: Mutex<Option<(String, [Arc<Image>; 2])>> = Mutex::new(None);
    let key = format!("{name}{ink}");
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, i)) = last.as_ref().filter(|(k, _)| *k == key) {
        return i.clone();
    }
    let mut word = String::new();
    let mut x = 0;
    for ch in name.chars().take(12) {
        for (r, bits) in letter(ch).into_iter().enumerate() {
            for b in 0..5 {
                if bits >> (4 - b) & 1 == 1 {
                    word.push_str(&format!("M{} {}h3v3h-3z", (x + b) * 3, r * 3));
                }
            }
        }
        x += 6;
    }
    let step = (x * 3 + 16).max(40);
    let pics = [0.0f32, 260.0].map(|corner| {
        let mut tiles = String::new();
        for r in 0..16 {
            for q in 0..(620 / step + 2) {
                let (tx, ty) = (q * step - 200 + (r % 2) * step / 2, r * 32 - 40);
                // Where the word's middle lands once turned, so how far from the corner it is.
                let (dx, dy) = ((tx + step / 2 - 130) as f32, (ty + 7 - 130) as f32);
                let (sin, cos) = (-38f32).to_radians().sin_cos();
                let (mx, my) = (130.0 + dx * cos - dy * sin, 130.0 + dx * sin + dy * cos);
                let a = 0.045 * (1.0 - (mx - corner).hypot(my) / 230.0).clamp(0.0, 1.0);
                if a > 0.002 {
                    tiles.push_str(&format!(r#"<path transform="translate({tx} {ty})" fill-opacity="{a:.3}" d="{word}"/>"#));
                }
            }
        }
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="520" height="520" viewBox="0 0 260 260"><g transform="rotate(-38 130 130)" fill="{ink}">{tiles}</g></svg>"#);
        Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
    });
    *last = Some((key, pics.clone()));
    pics
}

fn letter(ch: char) -> [u8; 5] {
    match ch {
        'A' => [14, 17, 31, 17, 17],
        'B' => [30, 17, 30, 17, 30],
        'C' => [15, 16, 16, 16, 15],
        'D' => [30, 17, 17, 17, 30],
        'E' => [31, 16, 30, 16, 31],
        'F' => [31, 16, 30, 16, 16],
        'G' => [15, 16, 19, 17, 15],
        'H' => [17, 17, 31, 17, 17],
        'I' => [31, 4, 4, 4, 31],
        'J' => [1, 1, 1, 17, 14],
        'K' => [17, 18, 28, 18, 17],
        'L' => [16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 17, 17],
        'N' => [17, 25, 21, 19, 17],
        'O' => [14, 17, 17, 17, 14],
        'P' => [30, 17, 30, 16, 16],
        'Q' => [14, 17, 17, 18, 13],
        'R' => [30, 17, 30, 18, 17],
        'S' => [15, 16, 14, 1, 30],
        'T' => [31, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 10, 4],
        'W' => [17, 17, 21, 27, 17],
        'X' => [17, 10, 4, 10, 17],
        'Y' => [17, 10, 4, 4, 4],
        'Z' => [31, 2, 4, 8, 31],
        '0'..='9' => [[14, 19, 21, 25, 14], [4, 12, 4, 4, 14], [30, 1, 14, 16, 31], [30, 1, 14, 1, 30], [17, 17, 31, 1, 1], [31, 16, 30, 1, 30], [14, 16, 30, 17, 14], [31, 1, 2, 4, 4], [14, 17, 14, 17, 14], [14, 17, 15, 1, 14]][ch as usize - '0' as usize],
        '-' => [0, 0, 14, 0, 0],
        _ => [0; 5],
    }
}
