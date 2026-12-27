//! The Usage page (Charles, 27 Dec: "voici les infos à display, juste adapté les au style que nous
//! avons", after T3 Code's usage page): what each coding CLI cost and used, by day, by kind of token
//! and by model, and how far each subscription's windows are from running out. All of it is read
//! from the CLIs' own logs on this computer (core usage.rs, limits.rs). Costs are what the tokens
//! would cost on the makers' API: a subscription does not bill them, and the page says so.

use super::crew::Face;
use super::pagekit::{action, blank, pixel, Blank, Choice};
use super::*;
use backspace_core::accounts::Accounts;
use backspace_core::limits::{self, Track, SESSION, WEEK};
use backspace_core::usage::{Cost, Tokens};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::RenderImage;
use image::{Rgba, RgbaImage};
use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

const DAY: u64 = 86_400_000;
const PERIODS: [(&str, u32); 3] = [("7 days", 7), ("30 days", 30), ("90 days", 90)];
/// A chart's dot, in points.
const DOT: f32 = 2.0;
const CHART_H: f32 = 236.0;
/// Room for the numbers left of a chart.
const AXIS: f32 = 44.0;
/// How long the limits read stay good.
const EVERY: Duration = Duration::from_secs(45);
/// Rows in the breakdown before "Show all".
const ROWS: usize = 8;

/// One tool's use of one model on one local day.
struct Cell {
    tool: String,
    day: i64,
    model: String,
    tokens: Tokens,
    /// `None`: no price is known for some of it.
    cost: Option<Cost>,
}

/// The logs, added up.
pub(crate) struct Data {
    days: u32,
    today: i64,
    cells: Vec<Cell>,
    /// Each session's tool and its last day.
    sessions: Vec<(String, i64)>,
    limits: Vec<limits::Reading>,
}

type Pics = HashMap<&'static str, (String, Arc<RenderImage>)>;

pub(crate) struct State {
    data: Option<Arc<Data>>,
    loading: bool,
    period: usize,
    /// Cost, Tokens or Limits.
    tab: usize,
    /// Each day's amount instead of how it splits.
    amount: bool,
    provider: Option<String>,
    focus: Option<String>,
    day: Option<usize>,
    by_day: bool,
    all: bool,
    detail: bool,
    /// Detailed shows the session's window instead of the week's.
    session: bool,
    used: bool,
    burn: usize,
    future: usize,
    /// The login Detailed is on: its provider and account.
    login: Option<(String, String)>,
    pub(super) tracks: Vec<Track>,
    read_at: Option<Instant>,
    pics: std::cell::RefCell<Pics>,
    stale: std::cell::RefCell<Vec<Arc<RenderImage>>>,
}

impl Default for State {
    fn default() -> Self {
        State { data: None, loading: false, period: 1, tab: 0, amount: false, provider: None, focus: None, day: None, by_day: false, all: false, detail: false, session: false, used: false, burn: 0, future: 0, login: None, tracks: Vec::new(), read_at: None, pics: Default::default(), stale: Default::default() }
    }
}

fn home() -> std::path::PathBuf {
    std::env::var("USERPROFILE").or(std::env::var("HOME")).unwrap_or_default().into()
}

fn offset() -> i64 {
    use chrono::Offset;
    chrono::Local::now().offset().fix().local_minus_utc() as i64
}

/// The local day `ms` is in, counted from 1970.
fn day_of(ms: u64, off: i64) -> i64 {
    (ms as i64 / 1000 + off).div_euclid(86_400)
}

fn date(day: i64, f: &str) -> String {
    chrono::DateTime::from_timestamp(day * 86_400, 0).map_or_else(String::new, |d| d.format(f).to_string())
}

/// A provider as the accounts name it, from a log's tool.
fn provider(tool: &str) -> &str {
    if tool == "claude-code" { "claude" } else { tool }
}

fn tool_name(tool: &str) -> String {
    match tool {
        "claude-code" => "Claude Code".into(),
        "claude" => "Claude".into(),
        "codex" => "Codex".into(),
        "opencode" => "OpenCode".into(),
        t => t.to_string(),
    }
}

fn tone(tool: &str, dark: bool) -> Rgb {
    Rgb::hex(match (provider(tool), dark) {
        ("claude", _) => 0xe8835f,
        ("codex", true) => 0xd4d4d9,
        ("codex", false) => 0x55555c,
        ("opencode", _) => 0x4f9fc4,
        _ => 0x9a7bea,
    })
}

fn money(v: f64) -> String {
    match v {
        v if v >= 10_000.0 => format!("${:.1}k", v / 1000.0),
        v if v >= 1000.0 => format!("${},{:06.2}", (v / 1000.0) as u64, v % 1000.0),
        v if v > 0.0 && v < 0.01 => "<$0.01".into(),
        v => format!("${v:.2}"),
    }
}

fn count(n: f64) -> String {
    let (v, u) = match n {
        n if n >= 1e9 => (n / 1e9, "B"),
        n if n >= 1e6 => (n / 1e6, "M"),
        n if n >= 1e3 => (n / 1e3, "k"),
        _ => return format!("{n:.0}"),
    };
    if v >= 100.0 { format!("{v:.0}{u}") } else if v >= 10.0 { format!("{v:.1}{u}") } else { format!("{v:.2}{u}") }
}

/// "2h 41m", "4d 21h".
fn span(ms: u64) -> String {
    let m = ms / 60_000;
    match m {
        0..=59 => format!("{m}m"),
        60..=1439 => format!("{}h {}m", m / 60, m % 60),
        _ => format!("{}d {}h", m / 1440, m % 1440 / 60),
    }
}

fn at(ms: u64, f: &str) -> String {
    chrono::DateTime::from_timestamp_millis(ms as i64).map_or_else(String::new, |t| t.with_timezone(&chrono::Local).format(f).to_string())
}

/// The next round number up from `v`, to put at the top of a chart.
fn round_up(v: f64) -> f64 {
    let p = 10f64.powf(v.max(1e-9).log10().floor());
    [1.0, 1.5, 2.0, 3.0, 4.0, 5.0, 8.0, 10.0].iter().map(|k| k * p).find(|k| *k >= v).unwrap_or(v)
}

/// A picture made of dots: charts here are drawn as the app's backgrounds are, in an ordered dither.
struct Dots {
    cols: usize,
    rows: usize,
    px: Vec<[u8; 4]>,
}

impl Dots {
    fn new(w: f32, h: f32) -> Dots {
        let (cols, rows) = ((w / DOT).ceil().max(1.0) as usize, (h / DOT).ceil().max(1.0) as usize);
        Dots { cols, rows, px: vec![[0; 4]; cols * rows] }
    }

    fn set(&mut self, x: usize, y: usize, col: Rgb, a: f32) {
        if x < self.cols && y < self.rows {
            self.px[y * self.cols + x] = [col.0, col.1, col.2, (a.clamp(0.0, 1.0) * 255.0) as u8];
        }
    }

    /// Fills a column from row `y0` down to `y1`: a bright edge, then dots that thin out downward.
    /// `k` fades all of it.
    fn fall(&mut self, x: usize, y0: usize, y1: usize, col: Rgb, k: f32) {
        const B4: [f32; 16] = [0., 8., 2., 10., 12., 4., 14., 6., 3., 11., 1., 9., 15., 7., 13., 5.];
        let len = y1.saturating_sub(y0).max(1) as f32;
        for y in y0..y1.min(self.rows) {
            let p = 0.92 - 0.72 * ((y - y0) as f32 / len.max(24.0));
            let lit = y == y0 || p > (B4[(y % 4) * 4 + x % 4] + 0.5) / 16.0;
            self.set(x, y, col, k * if lit { 0.92 } else { 0.4 });
        }
    }

    fn image(self, w: f32, h: f32, scale: f32) -> RgbaImage {
        let step = DOT * scale;
        RgbaImage::from_fn((w * scale).round().max(1.0) as u32, (h * scale).round().max(1.0) as u32, |x, y| {
            let (cx, cy) = (((x as f32 + 0.5) / step) as usize, ((y as f32 + 0.5) / step) as usize);
            Rgba(self.px[cy.min(self.rows - 1) * self.cols + cx.min(self.cols - 1)])
        })
    }
}

fn load(days: u32, accounts: &Accounts) -> Data {
    let now = backspace_core::chat::now_ms();
    let off = offset();
    // A day more, so the first local day is whole.
    let sum = backspace_core::usage::scan(&home(), &accounts.list, now, days + 1, "", &[]);
    let mut by: BTreeMap<(String, i64, String), (Tokens, Option<Cost>)> = BTreeMap::new();
    let (mut sessions, mut limits) = (Vec::new(), Vec::new());
    for s in sum.sessions {
        if let (false, Some(last)) = (s.subagent, s.slices.iter().map(|x| x.hour).max()) {
            sessions.push((s.tool.clone(), day_of(last * 3_600_000, off)));
        }
        for x in s.slices {
            let (t, k) = by.entry((s.tool.clone(), day_of(x.hour * 3_600_000, off), x.model)).or_insert_with(|| (Tokens::default(), Some(Cost::default())));
            t.add(&x.tokens);
            *k = k.zip(x.cost).map(|(mut a, b)| {
                a.add(&b);
                a
            });
        }
        limits.extend(s.limits);
    }
    let cells = by.into_iter().map(|((tool, day, model), (tokens, cost))| Cell { tool, day, model, tokens, cost }).collect();
    Data { days, today: day_of(now, off), cells, sessions, limits }
}

/// What one tool adds up to over the period.
struct Tool {
    id: String,
    value: f64,
    sessions: usize,
}

impl Cauldron {
    fn spend_mut(&mut self) -> &mut State {
        &mut self.crew.spend
    }

    /// Reads the logs for the period picked, off the UI thread.
    pub(super) fn load_spend(&mut self, again: bool, cx: &mut Context<Self>) {
        let days = PERIODS[self.crew.spend.period].1;
        if self.crew.spend.loading || (!again && self.crew.spend.data.as_ref().is_some_and(|d| d.days >= days)) {
            return;
        }
        self.crew.spend.loading = true;
        let accounts = Accounts::load(&self.accounts_path());
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let d = cx.background_executor().spawn(async move { load(days, &accounts) }).await;
            let _ = this.update(cx, |this, cx| {
                let s = this.spend_mut();
                s.data = Some(Arc::new(d));
                s.loading = false;
                s.read_at = None;
                // The period may have been changed to a longer one meanwhile.
                this.load_spend(false, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Keeps what is left of each subscription fresh, for the foot, the notch and Limits.
    pub(super) fn read_limits(&mut self, cx: &mut Context<Self>) {
        let s = &mut self.crew.spend;
        if s.read_at.is_some_and(|t| t.elapsed() < EVERY) {
            return;
        }
        s.read_at = Some(Instant::now());
        let known = s.data.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let tracks = cx
                .background_executor()
                .spawn(async move {
                    let mut all = limits::load();
                    all.extend(known.iter().flat_map(|d| d.limits.iter().cloned()));
                    all.extend(limits::codex_now(&home()));
                    limits::tracks(all)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.crew.spend.tracks != tracks {
                    this.crew.spend.tracks = tracks;
                    *this.usage.borrow_mut() = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// A picture kept until what it shows changes.
    #[allow(clippy::too_many_arguments)]
    fn dots(&self, slot: &'static str, key: String, w: f32, h: f32, scale: f32, dark: bool, draw: impl FnOnce(&mut Dots)) -> AnyElement {
        let key = format!("{key}|{w:.0}x{h:.0}@{scale}{dark}");
        let mut pics = self.crew.spend.pics.borrow_mut();
        if pics.get(slot).is_none_or(|(k, _)| *k != key) {
            let mut d = Dots::new(w, h);
            draw(&mut d);
            let pic = Arc::new(super::dither::to_render(d.image(w, h, scale)));
            if let Some((_, old)) = pics.insert(slot, (key, pic)) {
                self.crew.spend.stale.borrow_mut().push(old);
            }
        }
        img(pics[slot].1.clone()).w(px(w)).h(px(h)).flex_none().into_any_element()
    }

    /// A subscription's name: the account's, or the CLI's for this computer's own login.
    fn login_name(accounts: &Accounts, t: &Track) -> String {
        accounts.list.iter().find(|a| a.id == t.login).map_or_else(|| tool_name(&t.provider), |a| a.name.clone())
    }

    /// Each login's fullest window: its name, percent left and when it resets (unix seconds).
    pub(super) fn limits_left(&self, accounts: &Accounts) -> Vec<(String, String, u64, u64)> {
        let now = backspace_core::chat::now_ms();
        let mut out: Vec<(&Track, u64, u64)> = Vec::new();
        for t in &self.crew.spend.tracks {
            let Some(left) = t.left(now) else { continue };
            let row = (t, left.round() as u64, t.resets(now).unwrap_or(0) / 1000);
            match out.iter_mut().find(|o| (&o.0.provider, &o.0.login) == (&t.provider, &t.login)) {
                Some(o) if o.1 > row.1 => *o = row,
                Some(_) => {}
                None => out.push(row),
            }
        }
        out.into_iter().map(|(t, l, r)| (t.provider.clone(), Self::login_name(accounts, t), l, r)).collect()
    }

    // ---- the page ----------------------------------------------------------------------------

    #[inline(never)]
    pub(super) fn usage_page_body(&self, pal: &'static Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        for old in self.crew.spend.stale.borrow_mut().drain(..) {
            let _ = window.drop_image(old);
        }
        let s = &self.crew.spend;
        let scale = window.scale_factor();
        let w = (self.thread_box.get().0.min(1160.0) - 52.0).max(280.0);
        let mut tools: Vec<String> = s.data.iter().flat_map(|d| d.cells.iter().map(|c| c.tool.clone())).collect();
        tools.extend(s.tracks.iter().map(|t| if t.provider == "claude" { "claude-code".into() } else { t.provider.clone() }));
        tools.sort();
        tools.dedup();
        let mut right = Vec::new();
        if s.tab < 2 {
            let today = day_of(backspace_core::chat::now_ms(), offset());
            let (name, days) = PERIODS[s.period];
            let hint = if w > 700.0 { format!("{} \u{2013} {}", date(today - days as i64 + 1, "%b %-d"), date(today, "%b %-d")) } else { String::new() };
            right.push(self.drop_pill("usage-period", "calendar", name.into(), hint, PERIODS.iter().enumerate().map(|(i, p)| (p.0.into(), String::new(), i == s.period)).collect(), |this, i, cx| {
                this.crew.spend.period = i;
                this.crew.spend.day = None;
                this.load_spend(false, cx);
            }, pal, cx));
        } else {
            let mut m: Vec<Choice> = vec![("Simple".into(), String::new(), !s.detail), ("Detailed".into(), String::new(), s.detail)];
            if s.detail {
                m.push((String::new(), "Limit".into(), false));
                m.extend([("Weekly".into(), String::new(), !s.session), ("Session".into(), String::new(), s.session)]);
                m.push((String::new(), "Chart".into(), false));
                m.extend([("What is left".into(), String::new(), !s.used), ("What is used".into(), String::new(), s.used)]);
                m.push((String::new(), "Burn rate".into(), false));
                m.extend(BURN.iter().enumerate().map(|(i, b)| (b.0.to_string(), String::new(), i == s.burn)));
                m.push((String::new(), "From now on".into(), false));
                m.extend(FUTURE.iter().enumerate().map(|(i, f)| (f.0.to_string(), String::new(), i == s.future)));
            }
            right.push(self.drop_pill("usage-view", "sliders-horizontal", if s.detail { "Detailed" } else { "Simple" }.into(), String::new(), m, |this, i, _| {
                let s = &mut this.crew.spend;
                match i {
                    0 | 1 => s.detail = i == 1,
                    3 | 4 => s.session = i == 4,
                    6 | 7 => s.used = i == 7,
                    9..=11 => s.burn = i - 9,
                    13.. => s.future = i - 13,
                    _ => {}
                }
            }, pal, cx));
        }
        if tools.len() > 1 {
            let mut m: Vec<Choice> = vec![("All tools".into(), String::new(), s.provider.is_none())];
            m.extend(tools.iter().map(|t| (tool_name(t), String::new(), s.provider.as_ref() == Some(t))));
            right.push(self.drop_pill("usage-tool", "bot", s.provider.as_deref().map_or("All tools".into(), tool_name), String::new(), m, |this, i, _| {
                let mut tools: Vec<String> = this.crew.spend.data.iter().flat_map(|d| d.cells.iter().map(|c| c.tool.clone())).chain(this.crew.spend.tracks.iter().map(|t| if t.provider == "claude" { "claude-code".into() } else { t.provider.clone() })).collect();
                tools.sort();
                tools.dedup();
                this.crew.spend.provider = i.checked_sub(1).and_then(|i| tools.get(i).cloned());
            }, pal, cx));
        }
        right.push(self.tipped("usage-again", super::crew::round("usage-again", "refresh-cw", "Read the logs again", pal).when(s.loading, |d| d.opacity(0.4)), "Read the logs again", Side::Below, pal, cx).on_click(cx.listener(|this, _, _, cx| {
            this.load_spend(true, cx);
            this.load_pages(cx);
            cx.notify();
        })).test_support().into_any_element());
        let mut kids = vec![div().mb(px(22.)).flex().child(Self::seg("usage-tab", &["Cost", "Tokens", "Limits"], s.tab, |this, i, _| this.crew.spend.tab = i, pal, cx)).into_any_element()];
        if s.tab == 2 {
            kids.push(self.limits_tab(w, scale, pal, cx));
        } else {
            kids.push(self.spend_tab(w, scale, pal, cx));
            kids.push(self.activity_card(pal).into_any_element());
        }
        self.sheet_page("usage-page", "Usage", "Read from the coding tools' own logs on this computer.", right, kids, pal)
    }

    /// Cost or Tokens.
    #[inline(never)]
    fn spend_tab(&self, w: f32, scale: f32, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.crew.spend;
        let (fg, fg3) = (c(pal.fg), c(pal.fg3));
        let dark = pal.panel.0 < 0x80;
        let Some(d) = s.data.clone() else {
            return blank(Blank { id: "usage-reading", coat: 0, face: Face::Work, title: "Reading your logs", body: "The first time takes a moment when there are many." }, None, pal);
        };
        let days = PERIODS[s.period].1 as i64;
        let from = d.today - days + 1;
        let cost = s.tab == 0;
        let mine = |t: &str| s.provider.as_deref().is_none_or(|p| p == t);
        let cells: Vec<&Cell> = d.cells.iter().filter(|c| c.day >= from && mine(&c.tool)).collect();
        if cells.is_empty() {
            let act = action("usage-start", "message-square-plus", "New chat", true, pal).on_click(cx.listener(|this, _, window, cx| {
                this.usage_page = false;
                this.new_thread(window, cx);
                cx.notify();
            }));
            return blank(Blank { id: "usage-none", coat: 0, face: Face::Curious, title: "Nothing used yet", body: "No Claude Code, Codex or OpenCode session in this period. It fills in by itself once you chat." }, Some(act.test_support().into_any_element()), pal);
        }
        let value = |c: &Cell| if cost { c.cost.map_or(0.0, |k| k.total()) } else { c.tokens.total() as f64 };
        let say = |v: f64| if cost { money(v) } else { count(v) };
        let mut tools: Vec<Tool> = Vec::new();
        for c in &cells {
            match tools.iter_mut().find(|t| t.id == c.tool) {
                Some(t) => t.value += value(c),
                None => tools.push(Tool { id: c.tool.clone(), value: value(c), sessions: d.sessions.iter().filter(|x| x.0 == c.tool && x.1 >= from).count() }),
            }
        }
        tools.sort_by(|a, b| b.value.total_cmp(&a.value));
        let total: f64 = tools.iter().map(|t| t.value).sum();
        let sessions: usize = tools.iter().map(|t| t.sessions).sum();
        let mut tok = Tokens::default();
        let mut spent = Cost::default();
        let mut unpriced = 0u64;
        for c in &cells {
            tok.add(&c.tokens);
            match &c.cost {
                Some(k) => spent.add(k),
                None => unpriced += c.tokens.total(),
            }
        }
        let read = tok.cache_read as f64 / tok.total().max(1) as f64 * 100.0;

        // The left: the total, then each tool. Pointing at one sets the others back.
        let plural = if sessions == 1 { "" } else { "s" };
        let mut side = div()
            .flex()
            .flex_col()
            .child(pixel(34.).text_color(fg).child(say(total)))
            .child(div().mt(px(4.)).text_size(px(12.5)).line_height(px(18.)).text_color(fg3).child(if cost { format!("{sessions} session{plural}, at API prices") } else { format!("{sessions} session{plural}, {read:.0}% read from cache") }))
            .when(cost && spent.saved >= 0.01, |d| d.child(div().text_size(px(12.5)).line_height(px(18.)).text_color(fg3).child(format!("The cache saved {}", money(spent.saved)))));
        let mut list = div().mt(px(16.)).flex().flex_col().gap(px(2.));
        for (i, t) in tools.iter().enumerate() {
            let back = s.focus.as_ref().is_some_and(|f| *f != t.id);
            let id = t.id.clone();
            list = list.child(
                div()
                    .id(("usage-by", i))
                    .mx(px(-8.))
                    .px(px(8.))
                    .py(px(7.))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .rounded(px(10.))
                    .when(back, |d| d.opacity(0.4))
                    .hover(|d| d.bg(ca(pal.fg, 0.04)))
                    .aria_label(format!("{}, {}", tool_name(&t.id), say(t.value)))
                    .child(self.tool_mark(&t.id, 16., pal))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .line_height(px(17.))
                            .child(div().flex().items_center().gap(px(6.)).text_size(px(13.)).text_color(fg).child(tool_name(&t.id)).child(div().size(px(7.)).rounded(px(2.)).bg(c(tone(&t.id, dark)))))
                            .child(div().text_size(px(12.)).text_color(fg3).child(format!("{} session{}", t.sessions, if t.sessions == 1 { "" } else { "s" }))),
                    )
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .flex_col()
                            .items_end()
                            .line_height(px(17.))
                            .font_features(tnum())
                            .child(div().text_size(px(13.)).text_color(fg).child(say(t.value)))
                            .child(div().text_size(px(12.)).text_color(fg3).child(format!("{:.1}%", t.value / total.max(1e-9) * 100.0))),
                    )
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        let f = &mut this.crew.spend.focus;
                        if *on {
                            *f = Some(id.clone());
                        } else if f.as_ref() == Some(&id) {
                            *f = None;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        side = side.child(list);

        // The right: the chart.
        let wide = w >= 720.0;
        let (side_w, gap) = (232.0, 36.0);
        let chart_w = if wide { w - side_w - gap } else { w };
        let chart = self.spend_chart(&cells, &tools, from, days as usize, chart_w, scale, cost, pal, cx);
        let label = |t: &'static str, sub: String| div().w(px(if wide { side_w } else { 150. })).flex_none().flex().flex_col().gap(px(2.)).child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(fg).child(t)).child(div().text_size(px(12.)).text_color(fg3).child(sub));
        let bar_w = if wide { chart_w } else { w - 150.0 - gap };
        let line = || div().flex().gap(px(gap)).pt(px(16.)).pb(px(16.)).border_t_1().border_color(ca(pal.fg, 0.06));
        let kinds = [("Input", tok.input as f64), ("Cache read", tok.cache_read as f64), ("Cache write", tok.cache_write as f64), ("Output", tok.output as f64)];
        let bills = [("Input", spent.input), ("Cache read", spent.cache_read), ("Cache write", spent.cache_write), ("Output", spent.output), ("Not split by its tool", spent.other)];
        let by_tokens = line().child(label("Tokens by type", format!("{}, {read:.1}% from cache", count(tok.total() as f64)))).child(self.kinds_bar("tokens", &kinds, count, bar_w, scale, pal));
        let by_cost = line().child(label("Cost by type", "What each would cost".into())).child(self.kinds_bar("costs", &bills, money, bar_w, scale, pal));
        let top = if wide { div().flex().gap(px(gap)).child(side.w(px(side_w)).flex_none()).child(chart) } else { div().flex().flex_col().gap(px(20.)).child(side).child(chart) };
        div()
            .flex()
            .flex_col()
            .child(top.pb(px(22.)))
            .child(if cost { by_cost } else { by_tokens })
            .child(self.breakdown(&cells, d.today, total, cost, wide, pal, cx))
            .when(cost && unpriced > 0, |d| d.child(div().pt(px(10.)).text_size(px(12.)).text_color(fg3).child(format!("{} tokens ran on models with no known price, so they count for nothing here.", count(unpriced as f64)))))
            .into_any_element()
    }

    fn tool_mark(&self, tool: &str, size: f32, pal: &'static Palette) -> AnyElement {
        match logos::cli_mark(provider(tool)).and_then(|n| logos::image(n, &pal.fg.to_hex())) {
            Some(m) => img(m).size(px(size)).flex_none().into_any_element(),
            None => glyph("bot", size, c(pal.fg3)).into_any_element(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn spend_chart(&self, cells: &[&Cell], tools: &[Tool], from: i64, days: usize, w: f32, scale: f32, cost: bool, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.crew.spend;
        let (fg, fg3) = (c(pal.fg), c(pal.fg3));
        let dark = pal.panel.0 < 0x80;
        let say = |v: f64| if cost { money(v) } else { count(v) };
        let mut by = vec![vec![0.0f64; tools.len()]; days];
        for c in cells {
            let v = if cost { c.cost.map_or(0.0, |k| k.total()) } else { c.tokens.total() as f64 };
            if let (Some(row), Some(t)) = (by.get_mut((c.day - from).max(0) as usize), tools.iter().position(|t| t.id == c.tool)) {
                row[t] += v;
            }
        }
        let sums: Vec<f64> = by.iter().map(|r| r.iter().sum()).collect();
        let max = round_up(sums.iter().cloned().fold(0.0, f64::max));
        let pw = (w - AXIS).max(120.0);
        let tones: Vec<Rgb> = tools.iter().map(|t| tone(&t.id, dark)).collect();
        let lit: Vec<f32> = tools.iter().map(|t| if s.focus.as_ref().is_none_or(|f| *f == t.id) { 1.0 } else { 0.2 }).collect();
        // Days as columns, a dot or more apart.
        let col = |i: usize, cols: usize, gap: usize| (i * cols / days, ((i + 1) * cols / days).saturating_sub(gap).max(i * cols / days + 1));
        let gap = if days > 40 { 1 } else { 2 };
        let key = format!("{}{:?}{lit:?}{days}{from}{cost}", s.amount, sums.iter().map(|v| (v * 1000.0) as u64).collect::<Vec<_>>());
        let small = 34.0;
        let (by2, sums2) = (by.clone(), sums.clone());
        let plot = if s.amount {
            self.dots("days", key, pw, CHART_H, scale, dark, |d| {
                let (cols, rows) = (d.cols, d.rows);
                for (i, row) in by2.iter().enumerate() {
                    let (x0, x1) = col(i, cols, gap);
                    let mut base = 0.0;
                    for (t, v) in row.iter().enumerate() {
                        let y = |v: f64| rows - (v / max.max(1e-9) * rows as f64).round() as usize;
                        let (y1, y0) = (y(base), y(base + v));
                        base += v;
                        for x in x0..x1 {
                            d.fall(x, y0, y1, tones[t], lit[t]);
                        }
                    }
                }
            })
        } else {
            let top = CHART_H - small - 10.0;
            let area = self.dots("share", key.clone(), pw, top, scale, dark, |d| {
                let (cols, rows) = (d.cols, d.rows);
                // A quiet day keeps the split of the one before it.
                let mut shares: Vec<Vec<f64>> = Vec::new();
                for (i, row) in by2.iter().enumerate() {
                    let s = if sums2[i] > 0.0 { row.iter().map(|v| v / sums2[i]).collect() } else { shares.last().cloned().unwrap_or_else(|| (0..row.len()).map(|t| if t == 0 { 1.0 } else { 0.0 }).collect()) };
                    shares.push(s);
                }
                for x in 0..cols {
                    let at = ((x as f64 + 0.5) / cols as f64 * days as f64 - 0.5).clamp(0.0, days as f64 - 1.0);
                    let (a, f) = (at as usize, at.fract());
                    let f = f * f * (3.0 - 2.0 * f);
                    let mut base = 0.0;
                    for t in 0..tones.len() {
                        let v = shares[a][t] + (shares[(a + 1).min(days - 1)][t] - shares[a][t]) * f;
                        let y = |v: f64| rows - (v.min(1.0) * rows as f64).round() as usize;
                        d.fall(x, y(base + v), y(base), tones[t], lit[t]);
                        base += v;
                    }
                }
            });
            let ink = pal.fg;
            let bars = self.dots("small", key, pw, small, scale, dark, |d| {
                let (cols, rows) = (d.cols, d.rows);
                for (i, v) in sums2.iter().enumerate() {
                    let (x0, x1) = col(i, cols, gap);
                    let y = rows - (v / max.max(1e-9) * rows as f64).round() as usize;
                    for x in x0..x1 {
                        d.fall(x, y, rows, ink, 0.4);
                    }
                }
            });
            div().flex().flex_col().gap(px(10.)).child(area).child(bars).into_any_element()
        };
        let mark = |top: f32, t: String| div().absolute().left_0().top(px(top - 7.0)).w(px(AXIS - 9.0)).text_right().child(t);
        let mut axis = div().absolute().inset_0().text_size(px(11.)).line_height(px(14.)).font_features(tnum()).text_color(fg3);
        let rule = |top: f32| div().absolute().left(px(AXIS)).right_0().top(px(top)).h(px(1.)).bg(ca(pal.fg, 0.05));
        let main_h = if s.amount { CHART_H } else { CHART_H - small - 10.0 };
        for k in 0..=2 {
            let y = main_h * k as f32 / 2.0;
            let v = 1.0 - k as f64 / 2.0;
            axis = axis.child(rule(y)).child(mark(y, if s.amount { if cost { format!("${}", count(max * v)) } else { count(max * v) } } else { format!("{:.0}%", v * 100.0) }));
        }
        if !s.amount {
            axis = axis.child(mark(CHART_H - small + 6.0, if cost { format!("${}", count(max)) } else { count(max) }));
        }
        let slot = pw / days as f32;
        let every = (62.0 / slot).ceil().max(1.0) as usize;
        let mut foot = div().relative().h(px(18.)).ml(px(AXIS)).text_size(px(11.)).text_color(fg3);
        for i in (0..days).rev().step_by(every) {
            let x = slot * (i as f32 + 0.5) - 30.0;
            foot = foot.child(div().absolute().left(px(x.min(pw - 60.0))).w(px(60.)).text_center().child(date(from + i as i64, "%b %-d")));
        }
        // The days take the pointer; the one under it says what it holds.
        let mut hits = div().absolute().left(px(AXIS)).top_0().w(px(pw)).h_full().flex();
        for (i, sum) in sums.iter().enumerate() {
            hits = hits.child(
                div()
                    .id(("usage-day", i))
                    .flex_1()
                    .h_full()
                    .when(s.day == Some(i), |d| d.bg(ca(pal.fg, 0.07)))
                    .aria_label(format!("{}, {}", date(from + i as i64, "%b %-d"), say(*sum)))
                    .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        let d = &mut this.crew.spend.day;
                        if *on {
                            *d = Some(i);
                        } else if *d == Some(i) {
                            *d = None;
                        }
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        let card = s.day.filter(|i| *i < days).map(|i| {
            let mut card = div()
                .w(px(190.))
                .p(px(10.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .rounded(px(12.))
                .bg(c(pal.raised))
                .border_1()
                .border_color(ca(pal.fg, 0.1))
                .shadow(lift(Lift::Card, pal))
                .text_size(px(12.))
                .font_features(tnum())
                .text_color(c(pal.fg2))
                .child(div().flex().justify_between().text_color(fg).font_weight(FontWeight::MEDIUM).child(date(from + i as i64, "%a, %b %-d")).child(say(sums[i])));
            for (t, v) in tools.iter().zip(&by[i]).filter(|(_, v)| **v > 0.0) {
                card = card.child(div().flex().items_center().gap(px(6.)).child(div().size(px(7.)).rounded(px(2.)).bg(c(tone(&t.id, dark)))).child(div().flex_1().child(tool_name(&t.id))).child(say(*v)));
            }
            let x = AXIS + slot * (i as f32 + 0.5);
            deferred(div().absolute().top(px(24.)).left(px(if x + 210.0 > w { x - 204.0 } else { x + 14.0 })).child(card)).with_priority(2)
        });
        div()
            .w(px(w))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(div().text_size(px(12.5)).text_color(fg3).child(if s.amount { "What each day adds up to" } else { "How each day splits between your tools" }))
                    .child(Self::seg("usage-chart", &["Share", "Amount"], s.amount as usize, |this, i, _| this.crew.spend.amount = i == 1, pal, cx)),
            )
            .child(div().relative().w(px(w)).h(px(CHART_H)).child(axis).child(div().absolute().left(px(AXIS)).top_0().child(plot)).child(hits).children(card))
            .child(foot)
            .into_any_element()
    }

    /// One bar split by kind, each kind its own density of dots, and its legend.
    fn kinds_bar(&self, slot: &'static str, kinds: &[(&'static str, f64)], say: fn(f64) -> String, w: f32, scale: f32, pal: &'static Palette) -> AnyElement {
        const DENSE: [f32; 5] = [0.95, 0.32, 0.55, 0.78, 0.2];
        let total: f64 = kinds.iter().map(|k| k.1).sum::<f64>().max(1e-9);
        let shares: Vec<f64> = kinds.iter().map(|k| k.1 / total).collect();
        let ink = pal.fg;
        let bar = self.dots(slot, format!("{:?}", shares.iter().map(|s| (s * 1e4) as u32).collect::<Vec<_>>()), w, 10.0, scale, pal.panel.0 < 0x80, |d| {
            let (cols, rows) = (d.cols, d.rows);
            let mut x = 0;
            for (k, s) in shares.iter().enumerate().filter(|(_, s)| **s > 0.0) {
                let end = (x + (s * cols as f64).round() as usize).max(x + 1);
                for cx in x..end.saturating_sub(1).max(x + 1) {
                    for y in 0..rows {
                        let on = (cx + y) % 2 == 0;
                        d.set(cx, y, ink, DENSE[k] * if on { 1.0 } else { 0.62 });
                    }
                }
                x = end;
            }
        });
        let mut legend = div().flex().flex_wrap().gap_x(px(16.)).gap_y(px(3.)).text_size(px(12.)).font_features(tnum()).text_color(c(pal.fg3));
        for (k, (name, v)) in kinds.iter().enumerate().filter(|(_, x)| x.1 > 0.0) {
            legend = legend.child(div().flex().items_center().gap(px(6.)).child(div().size(px(7.)).rounded(px(2.)).bg(ca(pal.fg, DENSE[k]))).child(*name).child(div().text_color(c(pal.fg)).child(say(*v))));
        }
        div().w(px(w)).flex().flex_col().gap(px(9.)).pt(px(4.)).child(div().rounded(px(3.)).overflow_hidden().child(bar)).child(legend).into_any_element()
    }

    /// The same total by model or by day.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn breakdown(&self, cells: &[&Cell], today: i64, total: f64, cost: bool, wide: bool, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.crew.spend;
        let (fg, fg3) = (c(pal.fg), c(pal.fg3));
        // Name, its tool, tokens, cost (none: no price known).
        let mut rows: Vec<(String, String, i64, u64, Option<f64>)> = Vec::new();
        for x in cells {
            let (name, tool) = if s.by_day { (date(x.day, "%a, %b %-d"), String::new()) } else { (x.model.clone(), x.tool.clone()) };
            let k = x.cost.map(|k| k.total());
            match rows.iter_mut().find(|r| r.0 == name && r.1 == tool) {
                Some(r) => {
                    r.3 += x.tokens.total();
                    // A day with some unpriced tokens still says what is known.
                    r.4 = match (r.4, k) {
                        (Some(a), Some(b)) => Some(a + b),
                        (a, b) => a.or(b),
                    };
                }
                None => rows.push((name, tool, x.day, x.tokens.total(), k)),
            }
        }
        let value = |r: &(String, String, i64, u64, Option<f64>)| if cost { r.4.unwrap_or(0.0) } else { r.3 as f64 };
        if s.by_day {
            rows.sort_by_key(|r| std::cmp::Reverse(r.2));
        } else {
            rows.sort_by(|a, b| value(b).total_cmp(&value(a)).then(b.3.cmp(&a.3)));
        }
        let top = rows.iter().map(value).fold(0.0, f64::max).max(1e-9);
        let n = rows.len();
        let num = |t: String, strong: bool| div().w(px(84.)).flex_none().text_right().font_features(tnum()).text_color(if strong { fg } else { fg3 }).child(t);
        let mut list = div().flex().flex_col();
        list = list.child(div().flex().items_center().gap(px(12.)).h(px(26.)).text_size(px(11.5)).text_color(fg3).child(div().flex_1().child(if s.by_day { "Day" } else { "Model" })).when(wide, |d| d.child(div().w(px(200.)).child("Share"))).child(num("Tokens".into(), false)).child(num("Cost".into(), false)));
        for (i, r) in rows.into_iter().take(if s.all { usize::MAX } else { ROWS }).enumerate() {
            let v = value(&r);
            list = list.child(
                div()
                    .id(("usage-row", i))
                    .h(px(34.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .border_t_1()
                    .border_color(ca(pal.fg, 0.05))
                    .text_size(px(12.5))
                    .aria_label(r.0.clone())
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .text_color(fg)
                            .when(!s.by_day, |d| d.child(self.tool_mark(&r.1, 14., pal)))
                            .child(div().truncate().child(if s.by_day && r.2 == today { "Today".to_string() } else { r.0.clone() })),
                    )
                    .when(wide, |d| {
                        d.child(
                            div()
                                .w(px(200.))
                                .flex()
                                .items_center()
                                .gap(px(9.))
                                .child(div().flex_1().h(px(4.)).rounded_full().bg(ca(pal.fg, 0.06)).child(div().h_full().w(relative((v / top) as f32)).rounded_full().bg(ca(pal.fg, 0.6))))
                                .child(div().w(px(42.)).text_right().text_size(px(12.)).font_features(tnum()).text_color(fg3).child(format!("{:.1}%", v / total.max(1e-9) * 100.0))),
                        )
                    })
                    .child(num(count(r.3 as f64), !cost))
                    .child(num(r.4.map_or("no price".into(), money), cost))
                    .test_support(),
            );
        }
        div()
            .pt(px(16.))
            .border_t_1()
            .border_color(ca(pal.fg, 0.06))
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().flex().items_center().justify_between().child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(fg).child("Breakdown")).child(Self::seg("usage-split", &["Model", "Day"], s.by_day as usize, |this, i, _| (this.crew.spend.by_day, this.crew.spend.all) = (i == 1, false), pal, cx)))
            .child(list)
            .when(n > ROWS, |d| {
                d.child(div().flex().justify_center().pt(px(6.)).child(action("usage-all", if s.all { "chevron-up" } else { "chevron-down" }, if s.all { "Show fewer".to_string() } else { format!("Show all {n}") }, false, pal).on_click(cx.listener(|this, _, _, cx| {
                    this.crew.spend.all = !this.crew.spend.all;
                    cx.notify();
                })).test_support()))
            })
            .into_any_element()
    }

    // ---- Limits ------------------------------------------------------------------------------

    #[inline(never)]
    fn limits_tab(&self, w: f32, scale: f32, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.crew.spend;
        let (fg, fg3) = (c(pal.fg), c(pal.fg3));
        let now = backspace_core::chat::now_ms();
        let accounts = Accounts::load(&self.accounts_path());
        let mine: Vec<&Track> = s.tracks.iter().filter(|t| s.provider.as_deref().is_none_or(|p| provider(p) == t.provider) && t.left(now).is_some()).collect();
        if mine.is_empty() {
            let act = action("usage-start", "message-square-plus", "New chat", true, pal).on_click(cx.listener(|this, _, window, cx| {
                this.usage_page = false;
                this.new_thread(window, cx);
                cx.notify();
            }));
            return blank(Blank { id: "limits-none", coat: 0, face: Face::Sleepy, title: "No limits known yet", body: "Claude Code says what is left each time it answers in Cauldron. Codex's limits come from its own logs. Say something to one of them first." }, Some(act.test_support().into_any_element()), pal);
        }
        let mut logins: Vec<(String, String)> = Vec::new();
        for t in &mine {
            let k = (t.provider.clone(), t.login.clone());
            if !logins.contains(&k) {
                logins.push(k);
            }
        }
        let wide = w >= 720.0;
        let mut body = div().flex().flex_col();
        if s.detail {
            let pick = s.login.clone().filter(|l| logins.contains(l)).unwrap_or_else(|| logins[0].clone());
            let len = if s.session { SESSION } else { WEEK };
            let of = |m: u64| mine.iter().find(|t| (&t.provider, &t.login) == (&pick.0, &pick.1) && t.minutes == m).copied();
            if let Some(t) = of(len).or_else(|| of(WEEK)).or_else(|| of(SESSION)) {
                body = body.child(self.limit_chart(t, &Self::login_name(&accounts, t), w, wide, now, scale, pal));
            }
        }
        const BARS: [[&str; 2]; 6] = [["l0", "l1"], ["l2", "l3"], ["l4", "l5"], ["l6", "l7"], ["l8", "l9"], ["la", "lb"]];
        let mut last = String::new();
        for (i, key) in logins.iter().enumerate().take(BARS.len()) {
            let of: Vec<&Track> = [SESSION, WEEK].iter().filter_map(|m| mine.iter().find(|t| (&t.provider, &t.login) == (&key.0, &key.1) && t.minutes == *m).copied()).collect();
            // When the first of its windows runs out at the pace of the last hours.
            let out = of.iter().filter_map(|t| t.runs_out(now, t.rate(now, Some(6.0))?)).min();
            let known = of.iter().any(|t| t.rate(now, Some(6.0)).is_some());
            let verdict = match out {
                Some(t) => format!("Runs out {} at this pace", at(t, "%a %H:%M")),
                None if known => "Enough at this pace".into(),
                None => "Not used right now".into(),
            };
            let name = Self::login_name(&accounts, of[0]);
            let half = ((if wide { w - 268.0 } else { w }) - 28.0) / 2.0;
            let mut bars = div().flex().gap(px(28.));
            for t in &of {
                let left = t.left(now).unwrap_or(100.0);
                let even = t.even(now);
                let (col, dark) = (tone(&key.0, pal.panel.0 < 0x80), pal.panel.0 < 0x80);
                let ink = pal.fg;
                let bar = self.dots(BARS[i][(t.minutes == WEEK) as usize], format!("{}{:.1}{:?}", key.0, left, even.map(|e| e.round())), half, 9.0, scale, dark, |d| {
                    let (cols, rows) = (d.cols, d.rows);
                    let end = (left / 100.0 * cols as f64).round() as usize;
                    let notch = even.map(|e| (e / 100.0 * cols as f64) as usize);
                    for x in 0..cols {
                        for y in 0..rows {
                            if notch == Some(x) {
                                d.set(x, y, ink, 1.0);
                            } else if notch.is_some_and(|n| x + 1 == n || x == n + 1) {
                            } else if x < end {
                                d.set(x, y, col, if (x + y) % 2 == 0 || x + 1 == end { 0.95 } else { 0.68 });
                            } else {
                                d.set(x, y, ink, 0.07);
                            }
                        }
                    }
                });
                let low = left < LOW as f64;
                bars = bars.child(
                    div()
                        .id(SharedString::from(format!("limit-{i}-{}", t.minutes)))
                        .w(px(half))
                        .flex()
                        .flex_col()
                        .gap(px(7.))
                        .aria_label(format!("{name}, {} {left:.0}% left", if t.minutes == WEEK { "weekly" } else { "session" }))
                        .child(
                            div()
                                .flex()
                                .justify_between()
                                .text_size(px(12.5))
                                .font_features(tnum())
                                .text_color(fg3)
                                .child(div().flex().gap(px(5.)).child(if t.minutes == WEEK { "Weekly" } else { "Session" }).child(div().font_weight(FontWeight::SEMIBOLD).text_color(if low { c(pal.warn) } else { fg }).child(format!("{left:.0}%"))).child("left"))
                                .child(t.resets(now).map_or("starts with the next message".into(), |r| format!("resets in {}", span(r - now)))),
                        )
                        .child(bar)
                        .test_support(),
                );
            }
            let first = key.0 != last;
            last = key.0.clone();
            let head = div()
                .w(px(if wide { 240. } else { w }))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(10.))
                .child(if first { self.tool_mark(&key.0, 18., pal) } else { div().size(px(18.)).flex_none().into_any_element() })
                .child(div().min_w_0().flex().flex_col().line_height(px(17.)).child(div().truncate().text_size(px(13.)).font_weight(FontWeight::MEDIUM).text_color(fg).child(name.clone())).child(div().text_size(px(12.)).text_color(if out.is_some() { c(pal.warn) } else { fg3 }).child(verdict)));
            let on = s.detail && s.login.as_ref().unwrap_or(&logins[0]) == key;
            let to = key.clone();
            body = body.child(
                div()
                    .id(("limit-login", i))
                    .mx(px(-10.))
                    .px(px(10.))
                    .py(px(14.))
                    .rounded(px(12.))
                    .when(i > 0 && first && !s.detail, |d| d.mt(px(8.)))
                    .when(on && logins.len() > 1, |d| d.bg(ca(pal.fg, 0.035)))
                    .when(s.detail && logins.len() > 1, |d| d.cursor_pointer().hover(|d| d.bg(ca(pal.fg, 0.05))))
                    .flex()
                    .when(!wide, |d| d.flex_col())
                    .gap(px(if wide { 28. } else { 10. }))
                    .aria_label(name)
                    .aria_selected(on)
                    .child(head)
                    .child(bars)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.crew.spend.login = Some(to.clone());
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        body.child(div().pt(px(14.)).text_size(px(12.)).line_height(px(17.)).text_color(fg3).child("The mark on a bar is where you would be if you used the window evenly. Claude's numbers move when it answers in Cauldron, so use elsewhere shows after your next message here.")).into_any_element()
    }

    /// Detailed: one window over time, with where it goes from here.
    #[allow(clippy::too_many_arguments)]
    #[inline(never)]
    fn limit_chart(&self, t: &Track, name: &str, w: f32, wide: bool, now: u64, scale: f32, pal: &'static Palette) -> AnyElement {
        let s = &self.crew.spend;
        let (fg, fg3) = (c(pal.fg), c(pal.fg3));
        let dark = pal.panel.0 < 0x80;
        let week = t.minutes == WEEK;
        let left = t.left(now).unwrap_or(100.0);
        let rate = t.rate(now, BURN[s.burn].1);
        let next = rate.unwrap_or(0.0) * FUTURE[s.future].1;
        let out = t.runs_out(now, next);
        let (back, on) = if week { (7 * DAY / 2, 11 * DAY / 2) } else { (9 * 3_600_000, 9 * 3_600_000) };
        let cw = if wide { w - 268.0 } else { w };
        let pw = cw - AXIS;
        let col = tone(&t.provider, dark);
        let (from, whole) = (now - back, back + on);
        let used = s.used;
        let key = format!("{}{}{}{:.1}{next:.3}{used}{}", t.provider, t.login, t.minutes, left, now / 600_000);
        let plot = self.dots("limit", key, pw, 190.0, scale, dark, |d| {
            let (cols, rows) = (d.cols, d.rows);
            let mut was: Option<usize> = None;
            for x in 0..cols {
                let ms = from + (x as f64 / cols as f64 * whole as f64) as u64;
                let v = if ms <= now { t.left(ms) } else { Some(t.ahead(now, ms, next)) };
                let Some(v) = v else {
                    was = None;
                    continue;
                };
                let v = if used { 100.0 - v } else { v };
                let y = ((1.0 - v / 100.0) * (rows - 1) as f64).round() as usize;
                let past = ms <= now;
                d.fall(x, y, rows, col, if past { 1.0 } else { 0.3 });
                // The line itself, also down the side where the window starts over.
                let (a, b) = was.map_or((y, y), |p| (p.min(y), p.max(y)));
                for yy in a..=b {
                    if past || (x + yy) % 4 < 2 {
                        d.set(x, yy, col, 1.0);
                    }
                }
                was = Some(y);
            }
        });
        let mut foot = div().relative().h(px(18.)).ml(px(AXIS)).text_size(px(11.)).text_color(fg3);
        let step = if week { DAY } else { 3 * 3_600_000 };
        let off = (offset() * 1000) as i64;
        let first = ((from as i64 + off).div_euclid(step as i64) + 1) * step as i64 - off;
        for ms in (first as u64..from + whole).step_by(step as usize) {
            let x = (ms - from) as f32 / whole as f32 * pw;
            if x > 24.0 && x < pw - 24.0 {
                foot = foot.child(div().absolute().left(px(x - 30.0)).w(px(60.)).text_center().child(at(ms, if week { "%a %-d" } else { "%H:%M" })));
            }
        }
        let mut axis = div().absolute().inset_0().text_size(px(11.)).line_height(px(14.)).font_features(tnum()).text_color(fg3);
        for k in 0..=2 {
            let y = 95.0 * k as f32;
            axis = axis.child(div().absolute().left(px(AXIS)).right_0().top(px(y)).h(px(1.)).bg(ca(pal.fg, 0.05))).child(div().absolute().left_0().top(px(y - 7.0)).w(px(AXIS - 9.0)).text_right().child(format!("{}%", 100 - 50 * k)));
        }
        let now_x = AXIS + back as f32 / whole as f32 * pw;
        let mark = div().absolute().left(px(now_x)).top(px(-4.)).h(px(194.)).w(px(1.)).bg(ca(pal.fg, 0.5));
        let tag = div().absolute().left(px(now_x + 6.)).top(px(-6.)).text_size(px(11.)).text_color(c(pal.fg2)).child("Now");
        let row = |k: &'static str, v: String, warn: bool| div().flex().justify_between().py(px(6.)).border_t_1().border_color(ca(pal.fg, 0.05)).text_size(px(12.5)).text_color(fg3).child(k).child(div().font_features(tnum()).text_color(if warn { c(pal.warn) } else { fg }).child(v));
        let fmt = if week { "%a %-d, %H:%M" } else { "%H:%M" };
        let side = div()
            .w(px(if wide { 240. } else { w }))
            .flex_none()
            .flex()
            .flex_col()
            .child(pixel(34.).text_color(fg).child(format!("{:.0}%", if used { 100.0 - left } else { left })))
            .child(div().mt(px(4.)).mb(px(18.)).flex().items_center().gap(px(7.)).text_size(px(12.5)).text_color(fg3).child(self.tool_mark(&t.provider, 14., pal)).child(format!("{name}, {} {}", if used { "used" } else { "left" }, if week { "this week" } else { "this session" })))
            .child(row("Runs out", match (rate, out) {
                (None, _) => "Not in use".into(),
                (_, Some(o)) => at(o, fmt),
                _ => "Not before the reset".into(),
            }, out.is_some()))
            .child(row("Next reset", t.resets(now).map_or("With the next message".into(), |r| at(r, fmt)), false))
            .child(row(BURN[s.burn].2, rate.map_or("Too early to say".into(), |r| format!("{r:.1}% an hour")), false));
        let chart = div()
            .w(px(cw))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(div().text_size(px(12.5)).text_color(fg3).child(format!("{} limit, {}. Fainter: from now on, {}", if week { "Weekly" } else { "Session" }, if used { "used" } else { "left" }, FUTURE[s.future].0.to_lowercase())))
            .child(div().relative().w(px(cw)).h(px(190.)).child(axis).child(div().absolute().left(px(AXIS)).top_0().child(plot)).child(mark).child(tag))
            .child(foot);
        div().flex().when(!wide, |d| d.flex_col()).gap(px(28.)).pb(px(18.)).mb(px(8.)).border_b_1().border_color(ca(pal.fg, 0.06)).child(side).child(chart).into_any_element()
    }
}

const LOW: u64 = super::usage::LOW;
/// How far back the burn rate looks: in the menu, in hours, and beside the number.
const BURN: [(&str, Option<f64>, &str); 3] = [("Last 6 hours", Some(6.0), "Burn rate, 6 h"), ("Last 24 hours", Some(24.0), "Burn rate, 24 h"), ("The whole window", None, "Burn rate, window")];
const FUTURE: [(&str, f64); 4] = [("Same as now", 1.0), ("Twice as much", 2.0), ("Half as much", 0.5), ("No usage", 0.0)];
