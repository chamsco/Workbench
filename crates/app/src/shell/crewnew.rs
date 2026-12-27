//! The Crew look's new chat and new project (Charles, 27 Dec: "show me version of the new design on
//! the new thread / project / chat"). It is the New thread screen (newthread.rs), its editor, drawer
//! and Start, in this look's clothes: the crew peeks over the box and the one you pick climbs on top.
//! Picking a bunny picks its folder; the empty place at the end of the row is a new project, whose
//! bunny gets its coat with its folder.

use super::crew::{art, dress, leaf, Face, CHIEF, PIXEL};
use super::*;
use backspace_core::chat::Scope;
use gpui_kit::prelude::FluentBuilder;
use std::time::Duration;

const BIG: f32 = 136.0;
/// A bunny not picked: how large it is drawn, and how much of it shows over the box.
const SMALL: f32 = 104.0;
const PEEKS: f32 = 74.0;
/// The least from one bunny to the next.
const STEP: f32 = 66.0;

impl Cauldron {
    /// The new chat is for a project that has no bunny yet.
    pub(super) fn crew_hiring(&self) -> bool {
        self.crew.hire && self.open.is_none()
    }

    /// A new project: its first chat makes it.
    pub(super) fn crew_hire(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings = None;
        self.new_thread(window, cx);
        self.crew.hire = true;
        self.start.folder = None;
        self.start.folder_forced = true;
        cx.notify();
    }

    /// Keeps the bunny on the new chat's box in step with the folder picked, however it was picked.
    pub(super) fn crew_follow(&mut self, cx: &App) {
        if self.open.is_some() {
            return;
        }
        // Before the chats load every folder would look new.
        if !matches!(self.threads, Threads::Ready(_)) {
            return;
        }
        // Picked by anything but the guess, it is picked.
        self.crew.auto &= !self.start.folder_forced && self.start.folder == self.crew.guess.1;
        if self.crew.auto {
            let said = self.start.input.as_ref().map_or_else(String::new, |(st, _)| st.read(cx).value().to_string());
            if said != self.crew.guess.0 {
                let to = {
                    let bunnies = self.bunnies();
                    let mut known: Vec<(String, Vec<&str>)> = bunnies.iter().filter(|k| k.key.starts_with("dir:")).filter_map(|k| Some((k.folder.clone()?, k.chats.iter().map(|t| t.title.as_str()).collect()))).collect();
                    for p in Prefs::load().projects {
                        if self.crew.home.as_ref() != Some(&p) && !known.iter().any(|k| k.0 == p) {
                            known.push((p, Vec::new()));
                        }
                    }
                    super::crewside::guess(&said, &known)
                };
                self.start.folder = to.clone();
                self.crew.guess = (said, to);
                self.crew.hire &= self.start.folder.is_some();
            }
        }
        let now = self.crew.cur.clone().unwrap_or_else(|| CHIEF.into());
        if let Some(p) = self.start.folder.clone() {
            let key = format!("dir:{p}");
            let bunnies = self.bunnies();
            // One of your agents may keep the same folder: it stays.
            if !self.crew.hire && bunnies.iter().any(|k| k.key == now && k.folder.as_ref() == Some(&p)) {
                return;
            }
            let known = bunnies.iter().any(|k| k.key == key);
            self.crew.hire = !known;
            if known {
                self.crew.cur = Some(key);
            }
        } else if !self.crew.hire && now.starts_with("dir:") {
            self.crew.cur = Some(CHIEF.into());
        }
    }

    /// Where a chat started here goes, and whether its folder was made for it: the chief works in the
    /// Cauldron workspace itself, a project with no folder picked gets one named from the ask.
    pub(super) fn crew_scope(&self, text: &str) -> (Scope, bool) {
        let agent = self.crew.cur.as_deref().filter(|_| !self.crew.hire).and_then(|k| k.strip_prefix("agent:")).map(str::to_string);
        let made = self.crew.hire && self.start.folder.is_none();
        let project = self.start.folder.clone().or_else(|| match (&agent, made) {
            (_, true) => Some(Prefs::new_stream_folder(text).display().to_string()),
            (Some(_), _) => None,
            _ => Some(Prefs::default_workspace().display().to_string()),
        });
        (Scope { project, agent, ..Scope::default() }, made)
    }

    /// The empty box names who you are writing to.
    pub(super) fn crew_says(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let says = if !self.crew.on || self.plan {
            String::new()
        } else if self.crew_hiring() {
            self.start.folder.as_deref().map_or_else(|| "Describe the project. It gets a folder and a bunny of its own.".into(), |p| format!("What should {} start with?", leaf(p)))
        } else if self.crew.auto && self.start.folder.is_none() {
            "What needs doing? The right bunny takes it.".into()
        } else {
            format!("What should {} work on?", self.bunny_now().map_or_else(|| "Chief".into(), |k| k.name))
        };
        if says == self.crew.says {
            return;
        }
        if let (Some((st, _)), false) = (&self.start.input, says.is_empty() && self.plan) {
            let text = if says.is_empty() { super::newthread::PLACEHOLDER.to_string() } else { says.clone() };
            st.update(cx, |s, cx| s.set_placeholder(text, window, cx));
        }
        self.crew.says = says;
    }

    /// Over the box: the logo and its name, then the crew looking over the box's edge.
    #[inline(never)]
    pub(super) fn crew_lineup(&self, w: f32, h: f32, typed: bool, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let hiring = self.crew_hiring();
        let bunnies = self.bunnies();
        let here = self.bunny_now().map(|k| k.key).filter(|_| !hiring);
        let room = (((w - BIG) / STEP).floor().max(0.0) as usize).max(1);
        let mut shown: Vec<usize> = (0..bunnies.len()).take(room).collect();
        if let Some(i) = bunnies.iter().position(|k| Some(&k.key) == here.as_ref()).filter(|i| !shown.contains(i)) {
            shown.pop();
            shown.push(i);
        }
        let n = shown.len() + 1;
        let step = ((w - BIG) / (n - 1) as f32).min(88.0);
        // Centred, so a small crew does not huddle in a corner.
        let x0 = (w - BIG - step * (n - 1) as f32) / 2.0;
        let place = |i: usize, on: bool| {
            let size = if on { BIG } else { SMALL };
            (x0 + step * i as f32 + (BIG - size) / 2.0, size)
        };
        let mut row = div().id("crew-line").relative().w(px(w)).h(px(BIG)).overflow_hidden();
        let mut top: Option<AnyElement> = None;
        for (slot, &i) in shown.iter().enumerate() {
            let k = &bunnies[i];
            let on = here.as_ref() == Some(&k.key);
            let (x, size) = place(slot, on);
            let rest = if on { 0.0 } else { BIG - PEEKS };
            let shut = on && self.crew.blink && !typed;
            let face = if on { if typed { Face::Curious } else { Face::Calm } } else { self.crew_mood(i, k, false, 16., backspace_core::chat::now_ms()).0 };
            let pic = |f: Face, lit: bool| img(art(k.coat, f, false)).absolute().inset_0().size(px(size)).when(!lit, |d| d.opacity(0.));
            let (key, folder, name) = (k.key.clone(), k.folder.clone(), k.name.clone());
            let el = div()
                .id(("crew-pick", slot))
                .absolute()
                .left(px(x))
                .size(px(size))
                .cursor_pointer()
                .aria_label(name.clone())
                .aria_selected(on)
                .child(pic(face, !shut))
                .when(on, |d| d.child(pic(Face::Blink, shut)))
                .when(!on, |d| d.opacity(0.5).hover(|d| d.opacity(1.)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.crew.hire = false;
                    this.crew.cur = Some(key.clone());
                    this.start.folder = folder.clone();
                    this.start.folder_forced = true;
                    this.crew_focus_new(window, cx);
                }))
                .test_support();
            let el = div().absolute().left_0().w_full().h(px(BIG)).child(el).with_animation(SharedString::from(format!("line:{}:{on}", k.key)), super::motion::spring(super::motion::FOLD), move |d, t| d.top(px(BIG + (rest - BIG) * t))).into_any_element();
            if on {
                top = Some(el);
            } else {
                row = row.child(el);
            }
        }
        // The empty place: the logo's outline until a folder gives the newcomer its coat.
        let (x, size) = place(n - 1, hiring);
        let coat = self.start.folder.as_deref().filter(|_| hiring).map(|p| {
            let mut age: Vec<(u64, &str)> = bunnies.iter().map(|k| (k.chats.iter().map(|t| t.created).min().unwrap_or(0), k.key.as_str())).collect();
            age.sort();
            let key = format!("dir:{p}");
            dress(&age.iter().map(|a| a.1).chain([key.as_str()]).collect::<Vec<_>>())[&key]
        });
        let shut = self.crew.blink;
        let face: AnyElement = match coat {
            Some(k) => div().relative().size(px(size)).child(img(art(k, if shut { Face::Blink } else { Face::Happy }, false)).size(px(size))).into_any_element(),
            None => super::brand::line(size * 0.86, if hiring { c(pal.fg) } else { ca(pal.fg, 0.9) }).ml(px(size * 0.07)).into_any_element(),
        };
        let rest = if !hiring { BIG - PEEKS } else if coat.is_some() { 0.0 } else { BIG - size * 0.8 };
        let slot = div()
            .id("crew-pick-new")
            .absolute()
            .left(px(x))
            .size(px(size))
            .cursor_pointer()
            .aria_label("New project")
            .aria_selected(hiring)
            .child(face)
            .when(!hiring, |d| d.opacity(0.28).hover(|d| d.opacity(0.9)))
            .on_click(cx.listener(|this, _, window, cx| {
                this.crew.hire = true;
                this.start.folder = None;
                this.start.folder_forced = true;
                this.crew_focus_new(window, cx);
            }))
            .test_support();
        row = row.child(div().absolute().left_0().w_full().h(px(BIG)).child(slot).with_animation(SharedString::from(format!("line:new:{hiring}:{coat:?}")), super::motion::spring(super::motion::FOLD), move |d, t| d.top(px(BIG + (rest - BIG) * t))));
        let logo = div()
            .id("crew-logo")
            .flex()
            .items_center()
            .gap(px(9.))
            .pb(px(22.))
            .child(super::brand::line(30., ca(pal.fg, 0.55)))
            .child(div().font_family(PIXEL).text_size(px(20.)).line_height(px(24.)).text_color(ca(pal.fg, 0.4)).child("CAULDRON"));
        div()
            .w_full()
            .flex()
            .flex_col()
            .when(h >= 560.0, |d| d.child(logo))
            .when(h >= 440.0, |d| d.child(row.children(top).test_support()))
            .into_any_element()
    }

    fn crew_focus_new(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((st, _)) = &self.start.input {
            st.clone().update(cx, |s, cx| s.focus(window, cx));
        }
        cx.notify();
    }

    /// A new project's first question, at the box's top: which folder. The recent ones with no bunny
    /// yet, any other, or a new one.
    #[inline(never)]
    pub(super) fn crew_folders(&self, pal: &'static Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.crew_hiring() {
            return None;
        }
        let taken: Vec<String> = self.bunnies().into_iter().map(|k| k.key).collect();
        let picked = self.start.folder.clone();
        let mut list: Vec<String> = Prefs::load().projects.into_iter().filter(|p| self.crew.home.as_ref() != Some(p) && !taken.contains(&format!("dir:{p}"))).take(3).collect();
        if let Some(p) = picked.clone().filter(|p| !list.contains(p)) {
            list.insert(0, p);
            list.truncate(3);
        }
        let chip = |id: ElementId, icon: &'static str, label: String, on: bool| {
            div()
                .id(id)
                .h(px(27.))
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(6.))
                .px(px(10.))
                .rounded_full()
                .border_1()
                .border_color(ca(pal.fg, if on { 0.22 } else { 0.07 }))
                .bg(ca(pal.fg, if on { 0.1 } else { 0.02 }))
                .hover(|d| d.bg(ca(pal.fg, 0.1)))
                .cursor_pointer()
                .text_size(px(12.5))
                .text_color(c(if on { pal.fg } else { pal.fg2 }))
                .aria_label(label.clone())
                .aria_selected(on)
                .child(glyph(icon, 13., c(if on { pal.fg } else { pal.fg3 })))
                .child(div().min_w_0().truncate().child(label))
        };
        let pick = |to: Option<String>| {
            cx.listener(move |this: &mut Self, _: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut Context<Self>| {
                this.start.folder = to.clone();
                this.start.folder_forced = true;
                this.crew_focus_new(window, cx);
            })
        };
        let mut row = div().id("crew-folders").flex().items_center().gap(px(6.)).pb(px(11.)).mb(px(6.)).border_b_1().border_color(ca(pal.fg, 0.06));
        row = row.child(chip("folder-fresh".into(), "sparkles", "New folder".into(), picked.is_none()).flex_none().on_click(pick(None)).test_support());
        for (i, p) in list.into_iter().enumerate() {
            row = row.child(chip(("folder-recent", i).into(), "folder", leaf(&p), picked.as_ref() == Some(&p)).on_click(pick(Some(p))).test_support());
        }
        let other = chip("folder-other".into(), "folder-plus", "Choose\u{2026}".into(), false).flex_none().on_click(cx.listener(|this, _, window, cx| this.pick_folder(window, cx)));
        Some(row.child(other.test_support()).test_support().into_any_element())
    }

    /// The new chat's row of controls, as an open chat has it.
    #[inline(never)]
    pub(super) fn crew_new_row(&self, add: AnyElement, effort: AnyElement, action: AnyElement, narrow: bool, pal: &'static Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .gap(px(7.))
            .child(add)
            .child(
                div()
                    .h(px(28.))
                    .min_w_0()
                    .flex_shrink(1.)
                    .flex()
                    .items_center()
                    .rounded_full()
                    .bg(ca(pal.fg, 0.05))
                    .border_1()
                    .border_color(ca(pal.fg, 0.07))
                    .child(self.route_chip("nt-model", super::subs::PickFor::New, self.start.route.as_ref(), pal, cx))
                    .child(effort),
            )
            .when(!narrow, |d| d.child(self.mode_pill("nt-mode", pal, cx)))
            .child(div().flex_1())
            .when(!narrow, |d| d.child(self.trust_chip("nt-trust", pal, cx)))
            .child(action)
    }

    /// Shows or drops the rail's card for a bunny, after a moment, so crossing the rail does not flash
    /// cards and the pointer can reach the one that is up.
    pub(super) fn crew_peek(&mut self, to: Option<String>, cx: &mut Context<Self>) {
        if to.is_some() && self.crew.peek.is_some() {
            self.crew.peek = to;
            self.crew.peek_wait = None;
            cx.notify();
            return;
        }
        let wait = Duration::from_millis(if to.is_some() { 160 } else { 180 });
        self.crew.peek_wait = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |t, cx| {
                t.crew.peek = to;
                cx.notify();
            });
        }));
    }
}
