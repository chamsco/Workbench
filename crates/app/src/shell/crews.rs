//! Crews (Charles, 27 Dec: "create like different crews ... if you click a crew, this crew is for a
//! specific thing", after Capy's captains and Grok's bots): a crew is a captain with the agents it
//! leads, kept for one purpose in one folder. Its page shows what it is for, who is in it and what
//! each is doing; an agent may also stand on its own. Chats stay where they were: an agent is a
//! bunny there, and picking a crew over the sidebar shows only its bunnies.

use super::crew::{art, leaf, Bunny, Face, CHIEF};
use super::crewside::{said, AMBER, BLUE};
use super::pagekit::{action, blank, pixel, sheet, Blank};
use super::*;
use backspace_core::agents::{Agent, Lead};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder;

/// The agents offered: (name, job).
const ROLES: [(&str, &str); 7] = [
    ("Builder", "Builds features end to end: reads the code first, makes the change, and checks that it runs."),
    ("Fixer", "Finds what causes a bug and fixes the cause, not the symptom, then shows that it is gone."),
    super::captain::ROLES[0],
    super::captain::ROLES[2],
    super::captain::ROLES[1],
    ("Designer", "Designs screens and their empty, loading and error states in the product's own style."),
    ("Researcher", "Searches the web and the code, compares the options, and reports with its sources."),
];

/// A crew to start from: its name, what it is for, and who is in it (into `ROLES`).
const STARTS: [(&str, &str, &[usize]); 5] = [
    ("Ship features", "Takes a feature from the ask to a tested change that is ready to merge.", &[0, 2, 3]),
    ("Fix bugs", "Reproduces what is reported, finds the cause and fixes it.", &[1, 2]),
    ("Design", "Draws the screens, then checks that what is built matches them.", &[5, 3]),
    ("Research", "Looks into a question and comes back with a recommendation and its sources.", &[6, 4]),
    ("Docs", "Keeps the guides, the release notes and the words in the app up to date.", &[4, 3]),
];

#[derive(Clone, PartialEq)]
pub(crate) enum Kind {
    Crew,
    /// A new agent, in this captain's crew or on its own.
    Agent(Option<String>),
    /// Changing this agent's name and job.
    Edit(String),
}

type Field = (Entity<TextareaState>, Subscription);

/// The form for a crew or an agent.
pub(crate) struct Form {
    pub(super) kind: Kind,
    name: (Entity<InputState>, Subscription),
    job: Field,
    roles: Vec<usize>,
    container: bool,
    /// Turned off, by `captain::ACCESS`.
    off: [bool; 3],
    more: bool,
    error: Option<String>,
}

fn fold(d: Div, on: bool, pal: &'static Palette) -> Div {
    d.border_1().border_color(ca(pal.fg, if on { 0.24 } else { 0.08 })).bg(ca(pal.fg, if on { 0.1 } else { 0.02 }))
}

/// A pill to pick, or not.
fn chip(id: (&'static str, usize), on: bool, label: impl Into<SharedString>, pal: &'static Palette) -> Stateful<Div> {
    let label = label.into();
    fold(div(), on, pal)
        .id(id)
        .h(px(28.))
        .px(px(11.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded_full()
        .cursor_pointer()
        .text_size(px(12.5))
        .text_color(c(if on { pal.fg } else { pal.fg2 }))
        .hover(|d| d.bg(ca(pal.fg, 0.1)))
        .aria_label(label.clone())
        .aria_selected(on)
        .when(on, |d| d.child(glyph("check", 12., c(pal.fg))))
        .child(label)
}

impl Cauldron {
    /// Re-reads every agent.
    pub(super) fn load_roster(&mut self) {
        self.crew.roster = super::thread::agents().list();
    }

    /// A captain's crew, in its order.
    fn members(&self, cap: &Agent) -> Vec<Agent> {
        cap.lead.iter().flat_map(|l| &l.crew).filter_map(|id| self.crew.roster.iter().find(|a| &a.id == id).cloned()).collect()
    }

    /// Agents that lead no crew and are in none.
    fn loners(&self) -> Vec<Agent> {
        let led: Vec<&String> = self.start.captains.iter().filter_map(|c| c.lead.as_ref()).flat_map(|l| &l.crew).collect();
        self.crew.roster.iter().filter(|a| a.lead.is_none() && !led.contains(&&a.id)).cloned().collect()
    }

    /// Whether bunny `key` belongs to the crew picked over the sidebar.
    fn in_pick(&self, key: &str) -> bool {
        let Some(cap) = self.crew.pick.as_ref().and_then(|p| self.start.captains.iter().find(|c| &c.id == p)) else { return true };
        let Some(l) = &cap.lead else { return true };
        key.strip_prefix("agent:").is_some_and(|a| a == cap.id || l.crew.iter().any(|m| m == a)) || key.strip_prefix("dir:").is_some_and(|d| d == l.project)
    }

    /// The bunnies the sidebar shows: all, or the picked crew's, with the one on duty.
    pub(super) fn crew_shown(&self) -> Vec<Bunny<'_>> {
        let here = self.bunny_now().map(|k| k.key);
        self.bunnies().into_iter().filter(|k| k.key == CHIEF || self.in_pick(&k.key) || (self.open.is_some() && Some(&k.key) == here.as_ref())).collect()
    }

    /// Its bunny's coat and face now.
    pub(super) fn face_of(&self, id: &str) -> (usize, Face) {
        let now = backspace_core::chat::now_ms();
        let key = format!("agent:{id}");
        self.bunnies().iter().enumerate().find(|(_, k)| k.key == key).map_or((0, Face::Calm), |(i, k)| (k.coat, self.crew_mood(i, k, false, 8., now).0))
    }

    /// Over the sidebar's list: which crew it shows.
    pub(super) fn crew_switch(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let open = self.crew.pop == Some("crew-switch");
        let cur = self.crew.pick.as_ref().and_then(|p| self.start.captains.iter().find(|c| &c.id == p));
        let label = cur.map_or("CREW".to_string(), |c| c.name.to_uppercase());
        let mut d = div()
            .id("crew-switch")
            .relative()
            .h(px(26.))
            .min_w_0()
            .max_w(px(190.))
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(7.))
            .ml(px(-3.))
            .rounded(px(8.))
            .cursor_pointer()
            .hover(|d| d.bg(ca(pal.fg, 0.06)))
            .aria_label("Which crew to show")
            .aria_expanded(open)
            .child(div().min_w_0().truncate().child(label))
            .child(glyph("chevrons-up-down", 12., c(pal.fg3)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.crew.pop = if open { None } else { Some("crew-switch") };
                cx.notify();
            }));
        if open {
            let row = |id: (&'static str, usize), on: bool, icon: AnyElement, name: String, hint: String| {
                div()
                    .id(id)
                    .h(px(32.))
                    .px(px(7.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .rounded(px(9.))
                    .cursor_pointer()
                    .when(on, |d| d.bg(ca(pal.fg, 0.08)))
                    .hover(|d| d.bg(ca(pal.fg, 0.1)))
                    .aria_label(name.clone())
                    .aria_selected(on)
                    .child(div().w(px(22.)).flex_none().flex().justify_center().child(icon))
                    .child(div().flex_1().min_w_0().truncate().text_color(c(pal.fg)).child(name))
                    .child(div().flex_none().text_size(px(12.)).text_color(c(pal.fg3)).child(hint))
            };
            let mut menu = div().id("crew-switch-menu").w(px(250.)).p(px(5.)).flex().flex_col().rounded(px(13.)).bg(c(pal.raised)).border_1().border_color(ca(pal.fg, 0.1)).shadow(lift(Lift::Card, pal)).occlude().font_family(SANS).text_size(px(12.5)).on_mouse_down_out(cx.listener(|this, _, _, cx| {
                this.crew.pop = None;
                cx.notify();
            }));
            menu = menu.child(
                row(("crew-pick-one", 0), cur.is_none(), super::brand::line(17., c(pal.fg2)).into_any_element(), "Everyone".into(), String::new())
                    .on_click(cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        (this.crew.pick, this.crew.pop) = (None, None);
                        cx.notify();
                    }))
                    .test_support(),
            );
            for (i, cap) in self.start.captains.iter().enumerate() {
                let id = cap.id.clone();
                let (coat, face) = self.face_of(&cap.id);
                let n = 1 + cap.lead.as_ref().map_or(0, |l| l.crew.len());
                menu = menu.child(
                    row(("crew-pick-one", i + 1), cur.is_some_and(|c| c.id == cap.id), img(art(coat, face, true)).size(px(22.)).rounded(px(6.)).into_any_element(), cap.name.clone(), n.to_string())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            (this.crew.pick, this.crew.pop) = (Some(id.clone()), None);
                            cx.notify();
                        }))
                        .test_support(),
                );
            }
            menu = menu.child(div().h(px(1.)).mx(px(6.)).my(px(5.)).bg(ca(pal.fg, 0.08))).child(
                row(("crew-pick-one", 99), false, glyph("plus", 14., c(pal.fg2)).into_any_element(), "New crew".into(), String::new())
                    .on_click(cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.crew.pop = None;
                        this.open_crew_form(Kind::Crew, window, cx);
                    }))
                    .test_support(),
            );
            d = d.child(deferred(div().absolute().top(px(30.)).left_0().child(menu.test_support())).with_priority(4));
        }
        d.test_support().into_any_element()
    }

    /// Goes to the Crews page, on crew `id` or on all of them.
    pub(super) fn open_crews(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.settings = None;
        self.agent_open = None;
        self.autos_page = false;
        self.crew.form = None;
        self.crew.at = id;
        self.crew.confirm = None;
        // The form's folder was the crew's, not the next chat's.
        if self.open.is_none() {
            (self.start.folder, self.start.folder_forced, self.crew.hire, self.crew.auto) = (None, false, false, true);
        }
        self.select_section(section_of("Agents"), cx);
    }

    // ---- the page ----------------------------------------------------------------------------

    #[inline(never)]
    pub(super) fn crews_page(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        if let Some(cap) = self.crew.at.as_ref().and_then(|id| self.start.captains.iter().find(|c| &c.id == id)).cloned() {
            return self.crew_page(&cap, pal, cx);
        }
        let w = (self.thread_box.get().0.min(1160.0) - 52.0).max(260.0);
        let cols = if w >= 900.0 { 3 } else if w >= 560.0 { 2 } else { 1 };
        let cw = ((w - 14.0 * (cols - 1) as f32) / cols as f32).floor();
        let new = |id: &'static str, strong: bool, cx: &mut Context<Self>| action(id, "plus", "New crew", strong, pal).on_click(cx.listener(|this, _, window, cx| this.open_crew_form(Kind::Crew, window, cx))).test_support().into_any_element();
        let agent = |id: &'static str, cx: &mut Context<Self>| action(id, "bot", "New agent", false, pal).on_click(cx.listener(|this, _, window, cx| this.open_crew_form(Kind::Agent(None), window, cx))).test_support().into_any_element();
        let loners = self.loners();
        let mut kids: Vec<AnyElement> = Vec::new();
        let mut right = Vec::new();
        if self.start.captains.is_empty() && loners.is_empty() {
            let act = div().flex().gap(px(8.)).child(new("crews-first", true, cx)).child(agent("agents-first", cx));
            kids.push(blank(Blank { id: "crews-empty", coat: 3, face: Face::Curious, title: "No crews yet", body: "A crew has one purpose, a captain you talk to, and agents with their own jobs that it hands work to. For a single job, one agent on its own is enough." }, Some(act.into_any_element()), pal));
        } else {
            right = vec![agent("agent-new", cx), new("crew-new", true, cx)];
        }
        let mut grid = div().flex().flex_wrap().gap(px(14.));
        for (i, cap) in self.start.captains.iter().enumerate() {
            let members = self.members(cap);
            let all: Vec<&Agent> = std::iter::once(cap).chain(&members).collect();
            let (busy, waits) = self.crew_doing(&all);
            let mut faces = div().flex().items_end().h(px(74.)).pl(px(4.));
            for (n, a) in all.iter().take(5).enumerate() {
                let (coat, face) = self.face_of(&a.id);
                let size = if n == 0 { 88.0 } else { 70.0 };
                faces = faces.child(div().w(px(if n == 0 { 74. } else { 52. })).h(px(74.)).flex_none().overflow_hidden().relative().child(img(art(coat, face, false)).absolute().left(px(if n == 0 { -7. } else { -9. })).top(px(74.0 - size * 0.86)).size(px(size))));
            }
            let id = cap.id.clone();
            grid = grid.child(
                sheet(pal)
                    .id(("crew-card", i))
                    .w(px(cw))
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .cursor_pointer()
                    .hover(|d| d.bg(ca(pal.fg, 0.045)).border_color(ca(pal.fg, 0.14)))
                    .aria_label(format!("{}, {} agents", cap.name, all.len()))
                    .child(div().px(px(12.)).pt(px(12.)).border_b_1().border_color(ca(pal.fg, 0.08)).bg(linear_gradient(180., linear_color_stop(ca(pal.fg, 0.0), 0.), linear_color_stop(ca(pal.fg, 0.05), 1.))).child(faces))
                    .child(
                        div()
                            .p(px(15.))
                            .flex()
                            .flex_col()
                            .gap(px(5.))
                            .child(pixel(14.).truncate().text_color(c(pal.fg)).child(cap.name.to_uppercase()))
                            .child(div().h(px(38.)).text_size(px(13.)).line_height(px(19.)).line_clamp(2).text_color(c(pal.fg2)).child(if cap.job.trim().is_empty() { "No purpose written yet.".to_string() } else { cap.job.clone() }))
                            .child(
                                div()
                                    .mt(px(5.))
                                    .flex()
                                    .items_center()
                                    .gap(px(12.))
                                    .text_size(px(12.))
                                    .text_color(c(pal.fg3))
                                    .child(div().flex().items_center().gap(px(5.)).min_w_0().child(glyph("folder", 12., c(pal.fg3))).child(div().truncate().child(cap.lead.as_ref().map_or_else(String::new, |l| leaf(&l.project)))))
                                    .child(div().flex_none().child(format!("{} agents", all.len())))
                                    .child(div().flex_1())
                                    .child(Self::doing_word(busy, waits, pal)),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.crew.at = Some(id.clone());
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        if !self.start.captains.is_empty() {
            kids.push(grid.into_any_element());
        }
        let head = |t: &'static str, sub: &'static str| div().mt(px(26.)).mb(px(12.)).flex().items_baseline().gap(px(10.)).child(pixel(13.).text_color(c(pal.fg2)).child(t)).child(div().text_size(px(12.5)).text_color(c(pal.fg3)).child(sub));
        if !loners.is_empty() {
            kids.push(head("ON THEIR OWN", "One job each, no captain").into_any_element());
            let mut grid = div().flex().flex_wrap().gap(px(14.));
            for (i, a) in loners.iter().enumerate() {
                grid = grid.child(self.agent_card(("loner", i), a, None, cw, pal, cx));
            }
            kids.push(grid.into_any_element());
        }
        // A mission is a goal handed to the pipeline once; it is not a crew you keep.
        if !self.fam_views.is_empty() {
            kids.push(head("MISSIONS", "A goal handed over once").into_any_element());
            let mut list = sheet(pal).flex().flex_col();
            for (i, (name, goal, state, _)) in self.roster().1.into_iter().enumerate() {
                list = list.child(
                    div()
                        .id(("mission", i))
                        .h(px(42.))
                        .px(px(14.))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .when(i > 0, |d| d.border_t_1().border_color(ca(pal.fg, 0.05)))
                        .cursor_pointer()
                        .hover(|d| d.bg(ca(pal.fg, 0.04)))
                        .text_size(px(13.))
                        .aria_label(name.clone())
                        .child(div().flex_none().text_color(c(pal.fg)).child(name))
                        .child(div().flex_1().min_w_0().truncate().text_color(c(pal.fg3)).child(goal))
                        .child(div().flex_none().text_size(px(12.)).text_color(c(pal.fg2)).child(super::familiar::state_text(state)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.select_section(0, cx);
                            this.open_familiar(i);
                            cx.notify();
                        }))
                        .test_support(),
                );
            }
            kids.push(list.into_any_element());
        }
        self.sheet_page("agents-page", "Crews", "Who works for you. Each crew keeps to one purpose; the chats with them are under Chats.", right, kids, pal)
    }

    /// How many of these agents work now, and how many wait for you.
    fn crew_doing(&self, all: &[&Agent]) -> (usize, usize) {
        let d: Vec<_> = all.iter().map(|a| self.doing(&a.id)).collect();
        (d.iter().filter(|d| d.busy).count(), d.iter().filter(|d| !d.busy && (d.asks || d.failed)).count())
    }

    fn doing_word(busy: usize, waits: usize, pal: &'static Palette) -> AnyElement {
        let (col, t) = match (busy, waits) {
            (_, w) if w > 0 => (said(AMBER, pal), format!("{w} for you")),
            (b, _) if b > 0 => (said(BLUE, pal), format!("{b} working")),
            _ => (ca(pal.fg, 0.25), "Quiet".into()),
        };
        div().flex_none().flex().items_center().gap(px(6.)).child(div().size(px(7.)).rounded_full().bg(col)).child(t).into_any_element()
    }

    /// One agent: its bunny, its job, what it is doing. A click talks to it.
    #[inline(never)]
    fn agent_card(&self, id: (&'static str, usize), a: &Agent, cap: Option<&Agent>, w: f32, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let (coat, face) = self.face_of(&a.id);
        let d = self.doing(&a.id);
        let leads = a.lead.is_some();
        let step = d.busy.then(|| match &self.threads {
            Threads::Ready(v) => v.iter().find(|t| t.busy && t.agent.as_deref() == Some(a.id.as_str())).and_then(|t| self.crew.doing.get(&t.id).cloned()),
            _ => None,
        }).flatten();
        let sure = self.crew.confirm.as_deref() == Some(a.id.as_str());
        let (talk, edit, del, of) = (a.id.clone(), a.id.clone(), a.id.clone(), cap.map(|c| c.id.clone()));
        let hover = SharedString::from(format!("agent-{}", a.id));
        let tool = |name: &'static str, icon: &'static str, label: &'static str| super::crew::round((name, id.1 * 4 + if id.0 == "loner" { 2000 } else { 0 }), icon, label, pal);
        let mut tools = div().absolute().top(px(10.)).right(px(10.)).flex().opacity(if sure { 1. } else { 0. }).group_hover(hover.clone(), |s| s.opacity(1.));
        tools = tools.child(tool("agent-edit", "pencil", "Change its name or job").on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.open_crew_form(Kind::Edit(edit.clone()), window, cx);
        })).test_support());
        if !leads {
            tools = tools.child(if sure {
                action(("agent-sure", id.1), "", "Remove it?", false, pal).h(px(26.)).text_color(c(pal.bad)).on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.remove_agent(&del, of.as_deref(), cx);
                })).test_support().into_any_element()
            } else {
                tool("agent-remove", "trash", "Remove this agent").on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.crew.confirm = Some(del.clone());
                    cx.notify();
                })).test_support().into_any_element()
            });
        }
        let (busy, waits) = (d.busy as usize, (!d.busy && (d.asks || d.failed)) as usize);
        let model = subs::route_label(&self.start.providers, Some(&a.route));
        sheet(pal)
            .id(id)
            .group(hover)
            .relative()
            .w(px(w))
            .h(px(128.))
            .flex()
            .overflow_hidden()
            .cursor_pointer()
            .hover(|d| d.bg(ca(pal.fg, 0.045)).border_color(ca(pal.fg, 0.14)))
            .aria_label(format!("{}, {}", a.name, a.job))
            .child(div().w(px(112.)).mr(px(10.)).h_full().flex_none().relative().overflow_hidden().child(img(art(coat, face, false)).absolute().left(px(-2.)).bottom(px(-6.)).size(px(112.))))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .py(px(14.))
                    .pr(px(14.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .child(pixel(13.).truncate().text_color(c(pal.fg)).child(if leads { "CAPTAIN".to_string() } else { a.name.to_uppercase() }))
                    .child(div().flex_1().text_size(px(12.5)).line_height(px(17.)).line_clamp(3).text_color(c(pal.fg2)).child(if leads {
                        "You talk to it. It plans, hands the work out and checks what comes back.".to_string()
                    } else if a.job.trim().is_empty() {
                        "Helps with whatever you ask.".into()
                    } else {
                        a.job.clone()
                    }))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .text_size(px(12.))
                            .text_color(c(pal.fg3))
                            .child(self.crew_logo(&a.route, pal))
                            .child(div().flex_1().min_w_0().truncate().child(step.unwrap_or(model)))
                            .child(Self::doing_word(busy, waits, pal)),
                    ),
            )
            .child(tools)
            .on_click(cx.listener(move |this, _, window, cx| this.show_agent(&talk, window, cx)))
            .test_support()
            .into_any_element()
    }

    /// One crew.
    #[inline(never)]
    fn crew_page(&self, cap: &Agent, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let w = (self.thread_box.get().0.min(1160.0) - 52.0).max(260.0);
        let cols = if w >= 980.0 { 3 } else if w >= 600.0 { 2 } else { 1 };
        let cw = ((w - 14.0 * (cols - 1) as f32) / cols as f32).floor();
        let members = self.members(cap);
        let (talk, add, edit, only, gone) = (cap.id.clone(), cap.id.clone(), cap.id.clone(), cap.id.clone(), cap.id.clone());
        let sure = self.crew.confirm.as_ref() == Some(&cap.id);
        let right = vec![
            action("crew-edit", "pencil", "Edit", false, pal).on_click(cx.listener(move |this, _, window, cx| this.open_crew_form(Kind::Edit(edit.clone()), window, cx))).test_support().into_any_element(),
            action("crew-add", "bot", "Add an agent", false, pal).on_click(cx.listener(move |this, _, window, cx| this.open_crew_form(Kind::Agent(Some(add.clone())), window, cx))).test_support().into_any_element(),
            action("crew-talk", "message-square", "Talk to the captain", true, pal).on_click(cx.listener(move |this, _, window, cx| this.show_agent(&talk, window, cx))).test_support().into_any_element(),
        ];
        let folder = cap.lead.as_ref().map(|l| l.project.clone()).unwrap_or_default();
        let mut kids: Vec<AnyElement> = Vec::new();
        kids.push(
            div()
                .mb(px(18.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(action("crews-back", "arrow-left", "All crews", false, pal).on_click(cx.listener(|this, _, _, cx| this.open_crews(None, cx))).test_support())
                .child(div().flex().items_center().gap(px(6.)).px(px(6.)).text_size(px(12.5)).text_color(c(pal.fg3)).child(glyph("folder", 13., c(pal.fg3))).child(leaf(&folder)))
                .child(div().flex_1())
                .child(action("crew-only", "list-filter", "Show only them in the sidebar", false, pal).on_click(cx.listener(move |this, _, _, cx| {
                    this.crew.pick = Some(only.clone());
                    cx.notify();
                })).test_support())
                .child(action("crew-gone", "", if sure { "Disband it? The agents stay, the captain goes" } else { "Disband" }, false, pal).when(sure, |d| d.text_color(c(pal.bad))).on_click(cx.listener(move |this, _, _, cx| {
                    if sure {
                        this.remove_agent(&gone, None, cx);
                    } else {
                        this.crew.confirm = Some(gone.clone());
                        cx.notify();
                    }
                })).test_support())
                .into_any_element(),
        );
        let mut grid = div().flex().flex_wrap().gap(px(14.));
        for (i, a) in std::iter::once(cap).chain(&members).enumerate() {
            grid = grid.child(self.agent_card(("member", i), a, Some(cap), cw, pal, cx));
        }
        kids.push(grid.into_any_element());
        // What it has open, the newest first, and its jobs on a clock.
        let half = if w >= 760.0 { ((w - 20.0) / 2.0).floor() } else { w };
        let ids: Vec<&str> = std::iter::once(cap).chain(&members).map(|a| a.id.as_str()).collect();
        let now = backspace_core::chat::now_ms();
        let mut chats: Vec<(&ThreadInfo, usize)> = self.bunnies().into_iter().flat_map(|k| k.chats.into_iter().filter(|t| t.agent.as_deref().is_some_and(|a| ids.contains(&a))).map(move |t| (t, k.coat))).collect();
        chats.sort_by_key(|(t, _)| (!t.busy, std::cmp::Reverse(t.updated)));
        let head = |t: &'static str| pixel(13.).mb(px(10.)).text_color(c(pal.fg2)).child(t);
        let row = |id: (&'static str, usize)| div().id(id).h(px(40.)).px(px(13.)).flex().items_center().gap(px(10.)).when(id.1 > 0, |d| d.border_t_1().border_color(ca(pal.fg, 0.05))).cursor_pointer().hover(|d| d.bg(ca(pal.fg, 0.04))).text_size(px(13.));
        let quiet = |t: &'static str| div().px(px(14.)).py(px(13.)).text_size(px(12.5)).line_height(px(18.)).text_color(c(pal.fg3)).child(t);
        let mut list = sheet(pal).overflow_hidden().flex().flex_col();
        if chats.is_empty() {
            list = list.child(quiet("No chats yet. Tell the captain what you need and it hands the work out."));
        }
        for (i, (t, coat)) in chats.into_iter().take(8).enumerate() {
            let (id, menu) = (t.id.clone(), t.id.clone());
            let says = if t.busy { self.crew.doing.get(&t.id).cloned().unwrap_or_else(|| "Working".into()) } else { super::crew::ago(t.updated, now) };
            list = list.child(
                row(("crew-chat-row", i))
                    .aria_label(t.title.clone())
                    .child(img(art(coat, if t.busy { Face::Work } else { Face::Calm }, true)).size(px(22.)).flex_none().rounded(px(6.)))
                    .child(div().flex_1().min_w_0().truncate().text_color(c(pal.fg)).child(t.title.clone()))
                    .child(div().flex_none().max_w(px(160.)).truncate().text_size(px(12.)).text_color(if t.busy { said(BLUE, pal) } else { c(pal.fg3) }).child(says))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, _, cx| this.open_stream_menu(menu.clone(), ev.position, cx)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.section = 0;
                        this.open_thread(id.clone());
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        let mut clock = sheet(pal).overflow_hidden().flex().flex_col();
        let jobs: Vec<(usize, _)> = self.autos.list.iter().enumerate().filter(|(_, (a, _))| a.id == cap.id).collect();
        if jobs.is_empty() {
            clock = clock.child(quiet("Nothing on a clock. A routine is a job the captain starts by itself, like a morning review of the open pull requests."));
        }
        for (n, (i, (_, r))) in jobs.into_iter().enumerate() {
            clock = clock.child(
                row(("crew-job", n))
                    .aria_label(r.name.clone())
                    .child(glyph("clock", 14., c(pal.fg3)))
                    .child(div().flex_1().min_w_0().truncate().text_color(c(pal.fg)).child(r.name.clone()))
                    .child(div().flex_none().text_size(px(12.)).text_color(c(pal.fg3)).child(r.summary()))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_automation(i, window, cx)))
                    .test_support(),
            );
        }
        kids.push(div().mt(px(28.)).flex().flex_wrap().gap(px(20.)).child(div().w(px(half)).child(head("CHATS")).child(list)).child(div().w(px(half)).child(head("ROUTINES")).child(clock)).into_any_element());
        let sub = if cap.job.trim().is_empty() { "No purpose written yet." } else { cap.job.trim() };
        self.sheet_page("crew-page", &cap.name, sub, right, kids, pal)
    }

    /// Removes an agent for good. Its chats stay; a captain's agents stay too, on their own.
    fn remove_agent(&mut self, id: &str, cap: Option<&str>, cx: &mut Context<Self>) {
        let agents = super::thread::agents();
        self.crew.confirm = None;
        let left = cap.and_then(|c| agents.get(c)).map(|mut c| {
            if let Some(l) = &mut c.lead {
                l.crew.retain(|m| m != id);
            }
            agents.save(c).map(|_| ())
        });
        if let Err(e) = left.unwrap_or(Ok(())).and_then(|_| agents.delete(id)) {
            self.send_error = Some(e.to_string());
        }
        if self.crew.pick.as_deref() == Some(id) {
            self.crew.pick = None;
        }
        if self.crew.at.as_deref() == Some(id) {
            self.crew.at = None;
        }
        self.start.captains = super::captain::load_captains();
        self.load_automations();
        cx.notify();
    }

    // ---- the form ----------------------------------------------------------------------------

    /// Opens the form in the card.
    pub(super) fn open_crew_form(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) {
        self.settings = None;
        self.new_thread(window, cx);
        self.crew.auto = false;
        self.start.folder_forced = true;
        self.section = section_of("Agents");
        let old = match &kind {
            Kind::Edit(id) => super::thread::agents().get(id),
            _ => None,
        };
        if let Kind::Agent(Some(cap)) = &kind {
            self.start.folder = super::thread::agents().get(cap).and_then(|c| c.lead).map(|l| l.project);
        }
        let team = kind == Kind::Crew || old.as_ref().is_some_and(|a| a.lead.is_some());
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(if team { "Name the crew" } else { "Name the agent" }));
        let name_sub = cx.subscribe_in(&name, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.save_crew_form(window, cx);
            }
            cx.notify();
        });
        let job = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8).placeholder(if team { "What is this crew for? One purpose works best." } else { "What does it do, and how should it do it?" }));
        let job_sub = cx.subscribe_in(&job, window, |_, _, _: &InputEvent, _, cx| cx.notify());
        if let Some(a) = &old {
            name.update(cx, |s, cx| s.set_value(a.name.clone(), window, cx));
            job.update(cx, |s, cx| s.set_value(a.job.clone(), window, cx));
        }
        name.read(cx).focus_handle(cx).focus(window, cx);
        self.crew.form = Some(Form { kind, name: (name, name_sub), job: (job, job_sub), roles: vec![0, 2], container: false, off: [false; 3], more: false, error: None });
        cx.notify();
    }

    /// Fills the form in from one of the ones offered.
    fn fill_crew_form(&mut self, name: &str, job: &str, roles: Option<&[usize]>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = &mut self.crew.form else { return };
        if let Some(r) = roles {
            f.roles = r.to_vec();
        }
        let (n, j) = (f.name.0.clone(), f.job.0.clone());
        n.update(cx, |s, cx| s.set_value(name.to_string(), window, cx));
        j.update(cx, |s, cx| s.set_value(job.to_string(), window, cx));
        cx.notify();
    }

    fn save_crew_form(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(f) = &self.crew.form else { return };
        let name = f.name.0.read(cx).value().trim().to_string();
        let job = f.job.0.read(cx).value().trim().to_string();
        let agents = super::thread::agents();
        let folder = self.start.folder.clone();
        let route = self.start.route.clone();
        let made = (|| -> Result<Option<String>, String> {
            if name.is_empty() {
                return Err("It needs a name.".into());
            }
            let save = |a: Agent| agents.save(a).map_err(|e| e.to_string());
            if let Kind::Edit(id) = &f.kind {
                let mut a = agents.get(id).ok_or("It is no longer here.")?;
                (a.name, a.job) = (name.clone(), job.clone());
                let a = save(a)?;
                return Ok(if a.lead.is_some() { Some(a.id) } else { self.crew.at.clone() });
            }
            let route = route.ok_or("Pick the model it runs on.")?;
            let kit = |n: &str, job: &str| {
                let mut a = Agent::new(n, route.clone());
                a.job = job.into();
                a.shared = folder.iter().cloned().collect();
                a.computer.kind = if f.container { "docker" } else { "folder" }.into();
                a.off = super::captain::ACCESS.iter().zip(f.off).filter(|(_, o)| *o).map(|((k, _), _)| k.to_string()).collect();
                a
            };
            match &f.kind {
                Kind::Agent(cap) => {
                    let a = save(kit(&name, &job))?;
                    if let Some(mut c) = cap.as_ref().and_then(|c| agents.get(c)) {
                        if let Some(l) = &mut c.lead {
                            l.crew.push(a.id);
                        }
                        return Ok(Some(save(c)?.id));
                    }
                    Ok(None)
                }
                _ => {
                    let project = folder.clone().ok_or("Pick the folder it works in.")?;
                    let mut crew = Vec::new();
                    for r in &f.roles {
                        crew.push(save(kit(ROLES[*r].0, ROLES[*r].1))?.id);
                    }
                    let mut cap = kit(&name, &job);
                    cap.lead = Some(Lead { project, crew });
                    Ok(Some(save(cap)?.id))
                }
            }
        })();
        match made {
            Ok(at) => {
                self.load_automations();
                self.open_crews(at, cx);
            }
            Err(e) => {
                if let Some(f) = &mut self.crew.form {
                    f.error = Some(e);
                }
            }
        }
        cx.notify();
    }

    #[inline(never)]
    pub(super) fn crew_form_view(&self, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(f) = &self.crew.form else { return div().into_any_element() };
        let team = f.kind == Kind::Crew;
        let (fg, fg3) = (c(pal.fg), c(pal.fg3));
        let edit = matches!(f.kind, Kind::Edit(_));
        let label = |t: &'static str| div().w(px(84.)).flex_none().pt(px(6.)).text_size(px(12.5)).text_color(fg3).child(t);
        let row = |t: &'static str, body: AnyElement| div().flex().gap(px(12.)).child(label(t)).child(div().flex_1().min_w_0().child(body));
        let wrap = || div().flex().flex_wrap().gap(px(6.));
        let mut starts = wrap().mb(px(4.));
        if team {
            for (i, (n, job, roles)) in STARTS.iter().enumerate() {
                starts = starts.child(chip(("crew-start", i), f.name.0.read(cx).value() == *n, *n, pal).on_click(cx.listener(move |this, _, window, cx| this.fill_crew_form(n, job, Some(roles), window, cx))).test_support());
            }
        } else if !edit {
            for (i, (n, job)) in ROLES.iter().enumerate() {
                starts = starts.child(chip(("agent-start", i), f.name.0.read(cx).value() == *n, *n, pal).on_click(cx.listener(move |this, _, window, cx| this.fill_crew_form(n, job, None, window, cx))).test_support());
            }
        }
        let well = |id: &'static str| div().id(id).w_full().px(px(13.)).rounded(px(12.)).border_1().border_color(ca(pal.fg, 0.09)).bg(ca(pal.fg, 0.03)).text_color(fg);
        let name = well("crew-name").h(px(42.)).flex().items_center().child(Input::new(&f.name.0).appearance(false).text_size(px(15.)).p_0());
        let job = well("crew-job-text").px(px(1.)).py(px(8.)).text_size(px(13.5)).child(Textarea::new(&f.job.0).appearance(false));
        let folder = self.start.folder.as_deref().map(leaf);
        let place = action("crew-folder", "folder", folder.clone().unwrap_or_else(|| if team { "Pick its folder".into() } else { "Any folder".into() }), false, pal)
            .relative()
            .child(glyph("chevron-down", 12., fg3))
            .on_click(cx.listener(|this, _, _, cx| {
                this.start.folder_menu = !this.start.folder_menu;
                cx.notify();
            }))
            .when(self.start.folder_menu, |d| d.child(deferred(div().absolute().top(px(34.)).left_0().child(self.folder_menu(None, pal, cx))).with_priority(3)));
        let model_open = self.start.route_menu == Some(subs::PickFor::New);
        let model = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().flex().child(div().h(px(29.)).flex().items_center().rounded_full().bg(ca(pal.fg, 0.05)).border_1().border_color(ca(pal.fg, 0.07)).child(self.route_chip("crew-model", subs::PickFor::New, self.start.route.as_ref(), pal, cx))))
            .when(model_open, |d| d.child(div().rounded(px(13.)).border_1().border_color(ca(pal.fg, 0.1)).bg(c(pal.raised)).child(self.route_tray(pal, cx))));
        let mut roles = wrap();
        for (i, (n, _)) in ROLES.iter().enumerate() {
            roles = roles.child(chip(("crew-role", i), f.roles.contains(&i), *n, pal).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(f) = &mut this.crew.form {
                    if let Some(at) = f.roles.iter().position(|r| *r == i) {
                        f.roles.remove(at);
                    } else {
                        f.roles.push(i);
                    }
                }
                cx.notify();
            })).test_support());
        }
        let mut access = wrap();
        for (i, (_, l)) in super::captain::ACCESS.iter().enumerate() {
            access = access.child(chip(("crew-access", i), !f.off[i], *l, pal).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(f) = &mut this.crew.form {
                    f.off[i] = !f.off[i];
                }
                cx.notify();
            })).test_support());
        }
        let machine = wrap().children(["This computer", "Its own container"].into_iter().enumerate().map(|(i, l)| {
            chip(("crew-machine", i), f.container == (i == 1), l, pal).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(f) = &mut this.crew.form {
                    f.container = i == 1;
                }
                cx.notify();
            }))
        }));
        let (title, sub, save) = match &f.kind {
            Kind::Crew => ("NEW CREW", "One purpose, a captain you talk to, and the agents it hands work to.", "Create the crew"),
            Kind::Agent(Some(_)) => ("NEW AGENT", "It joins the crew: the captain gives it work that fits its job.", "Add it to the crew"),
            Kind::Agent(None) => ("NEW AGENT", "One agent for one job, on its own. You talk to it directly.", "Create the agent"),
            Kind::Edit(_) => ("EDIT", "What it already has open keeps going as it was.", "Save"),
        };
        let more = f.more;
        let back = match &f.kind {
            Kind::Agent(c) => c.clone(),
            Kind::Edit(_) => self.crew.at.clone(),
            Kind::Crew => None,
        };
        // The newcomer looks over the card's edge, in the coat it is likely to get.
        let coat = match &f.kind {
            Kind::Edit(id) => self.face_of(id).0,
            _ => 1 + self.bunnies().len() % 7,
        };
        let card = div()
            .id("cap-form")
            .w_full()
            .flex()
            .flex_col()
            .gap(px(15.))
            .p(px(20.))
            .rounded(px(18.))
            .border_1()
            .border_color(ca(pal.fg, 0.09))
            .bg(c(pal.panel))
            .when(!edit, |d| d.child(starts))
            .child(name.test_support())
            .child(job.test_support())
            .when(team, |d| d.child(row("Agents", roles.into_any_element())))
            .when(!edit, |d| d.child(row("Folder", div().flex().child(place.test_support()).into_any_element())).child(row("Model", model.into_any_element())))
            .when(!edit && more, |d| d.child(row("May", access.into_any_element())).child(row("Runs on", machine.into_any_element())))
            .children(f.error.clone().map(|e| div().id("crew-error").text_size(px(12.5)).text_color(c(pal.bad)).aria_label(e.clone()).child(e).test_support()))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .when(!edit, |d| {
                        d.child(action("crew-more", if more { "chevron-up" } else { "chevron-down" }, if more { "Fewer options" } else { "More options" }, false, pal).on_click(cx.listener(|this, _, _, cx| {
                            if let Some(f) = &mut this.crew.form {
                                f.more = !f.more;
                            }
                            cx.notify();
                        })).test_support())
                    })
                    .when(team, |d| d.child(div().id("cap-mission").px(px(6.)).text_size(px(12.5)).text_color(fg3).cursor_pointer().hover(|d| d.text_color(fg)).aria_label("Hand a goal over once instead").child("Or a one-off mission").on_click(cx.listener(|this, _, window, cx| this.new_mission(window, cx))).test_support()))
                    .child(div().flex_1())
                    .child(action("crew-cancel", "", "Cancel", false, pal).on_click(cx.listener(move |this, _, _, cx| this.open_crews(back.clone(), cx))).test_support())
                    .child(action("crew-save", "check", save, true, pal).on_click(cx.listener(|this, _, window, cx| this.save_crew_form(window, cx))).test_support()),
            )
            .test_support();
        div()
            .id("cap-screen")
            .size_full()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .items_center()
            .px(px(24.))
            .pt(px(26.))
            .pb(px(24.))
            .child(
                div()
                    .w_full()
                    .max_w(px(620.))
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .items_end()
                            .justify_between()
                            .px(px(8.))
                            .child(div().pb(px(18.)).min_w_0().flex_1().child(pixel(20.).text_color(fg).child(title)).child(div().mt(px(3.)).text_size(px(13.)).line_height(px(18.)).text_color(fg3).child(sub)))
                            .child(div().w(px(116.)).h(px(84.)).flex_none().overflow_hidden().child(img(art(coat, if f.name.0.read(cx).value().is_empty() { Face::Curious } else { Face::Happy }, false)).size(px(116.)))),
                    )
                    .child(card),
            )
            .test_support()
            .into_any_element()
    }
}
