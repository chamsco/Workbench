//! What the pages in the card are made of in the Crew look (Charles, 27 Dec: "fais les pages tout
//! en suivant notre style"): the pixel title, pill switches and menus, and the bunny that says a
//! page is empty and what to do about it.

use super::crew::{art, Face, PIXEL};
use super::*;
use gpui_kit::prelude::FluentBuilder;

/// One line of a menu: its words, a quiet word at the end, and whether it is the one in force.
pub(super) type Choice = (String, String, bool);
type Pick = fn(&mut Cauldron, usize, &mut Context<Cauldron>);

/// The face for titles and totals.
pub(super) fn pixel(size: f32) -> Div {
    div().font_family(if super::crew::on() { PIXEL } else { SANS }).text_size(px(size)).line_height(px((size * 1.3).round()))
}

/// The white (or, in light, black) fill of what is picked or pressed first, and the ink on it.
pub(super) fn paper(pal: &Palette) -> (Hsla, Hsla) {
    let (p, i) = if pal.panel.0 < 0x80 { (0xf4f4f5, 0x0b0b0b) } else { (0x1c1c1f, 0xffffff) };
    (c(Rgb::hex(p)), c(Rgb::hex(i)))
}

/// A pill button; `strong` is the page's first action.
pub(super) fn action(id: impl Into<ElementId>, icon: &str, label: impl Into<SharedString>, strong: bool, pal: &'static Palette) -> Stateful<Div> {
    let label = label.into();
    let (paper, ink) = paper(pal);
    let col = if strong { ink } else { c(pal.fg2) };
    div()
        .id(id)
        .h(px(29.))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(6.))
        .px(px(12.))
        .rounded_full()
        .cursor_pointer()
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .text_color(col)
        .when(strong, |d| d.bg(paper).hover(|d| d.opacity(0.88)))
        .when(!strong, |d| d.bg(ca(pal.fg, 0.05)).border_1().border_color(ca(pal.fg, 0.07)).hover(|d| d.bg(ca(pal.fg, 0.1))))
        .pressed()
        .aria_label(label.clone())
        .when(!icon.is_empty(), |d| d.child(glyph(icon, 13., col)))
        .child(label)
}

/// A soft box on the page.
pub(super) fn sheet(pal: &'static Palette) -> Div {
    div().rounded(px(14.)).border_1().border_color(ca(pal.fg, 0.07)).bg(ca(pal.fg, 0.02))
}

/// Which bunny shows for a page with nothing on it, and what it says.
pub(super) struct Blank<'a> {
    pub id: &'static str,
    pub coat: usize,
    pub face: Face,
    pub title: &'a str,
    pub body: &'static str,
}

/// A page, or part of one, with nothing on it yet: a bunny peeking over a line, what goes here, and
/// the one thing to do about it.
pub(super) fn blank(b: Blank, act: Option<AnyElement>, pal: &'static Palette) -> AnyElement {
    const SIZE: f32 = 124.0;
    div()
        .id(b.id)
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .py(px(30.))
        .aria_label(format!("{}. {}", b.title, b.body))
        .child(div().h(px(SIZE * 0.8)).w(px(SIZE)).overflow_hidden().child(img(art(b.coat, b.face, false)).size(px(SIZE))))
        .child(div().w(px(220.)).h(px(1.)).bg(linear_gradient(90., linear_color_stop(ca(pal.fg, 0.03), 0.), linear_color_stop(ca(pal.fg, 0.28), 1.))))
        .child(pixel(16.).mt(px(16.)).text_center().text_color(c(pal.fg)).child(b.title.to_uppercase()))
        .child(div().mt(px(6.)).max_w(px(400.)).text_center().text_size(px(13.)).line_height(px(19.)).text_color(c(pal.fg3)).child(b.body))
        .children(act.map(|a| div().mt(px(16.)).child(a)))
        .test_support()
        .into_any_element()
}

impl Cauldron {
    /// A page: its pixel title and a line under it, controls at the right, then its parts.
    pub(super) fn sheet_page(&self, id: &'static str, title: &str, sub: &str, right: Vec<AnyElement>, kids: Vec<AnyElement>, pal: &'static Palette) -> AnyElement {
        let head = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .mb(px(18.))
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(pixel(20.).text_color(c(pal.fg)).child(title.to_uppercase()))
                    .child(div().text_size(px(13.)).line_height(px(18.)).text_color(c(pal.fg3)).child(sub.to_string())),
            )
            .child(div().flex().items_center().gap(px(8.)).children(right));
        div()
            .id(id)
            .size_full()
            .overflow_y_scroll()
            .child(div().w_full().max_w(px(1160.)).mx_auto().flex().flex_col().px(px(26.)).pt(px(6.)).pb(px(28.)).child(head).children(kids))
            .test_support()
            .into_any_element()
    }

    /// A pill switch: one of a few, the picked one on a lighter pill.
    pub(super) fn seg(id: &'static str, names: &[&'static str], on: usize, go: Pick, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let mut row = div().flex().flex_none().items_center().p(px(2.)).rounded_full().bg(ca(pal.fg, 0.045)).border_1().border_color(ca(pal.fg, 0.05));
        for (i, n) in names.iter().enumerate() {
            let lit = i == on;
            row = row.child(
                div()
                    .id((id, i))
                    .h(px(24.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .rounded_full()
                    .cursor_pointer()
                    .text_size(px(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if lit { c(pal.fg) } else { c(pal.fg3) })
                    .when(lit, |d| d.bg(ca(pal.fg, 0.11)))
                    .when(!lit, |d| d.hover(|d| d.text_color(c(pal.fg2))))
                    .aria_label(*n)
                    .aria_selected(lit)
                    .child(*n)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        go(this, i, cx);
                        cx.notify();
                    }))
                    .test_support(),
            );
        }
        row.into_any_element()
    }

    /// A pill that drops a menu. An empty name in `choices` is a line between groups.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn drop_pill(&self, id: &'static str, icon: &'static str, label: String, hint: String, choices: Vec<Choice>, go: Pick, pal: &'static Palette, cx: &mut Context<Self>) -> AnyElement {
        let open = self.crew.pop == Some(id);
        let mut pill = action(id, icon, label, false, pal)
            .relative()
            .aria_expanded(open)
            .when(!hint.is_empty(), |d| d.child(div().text_color(c(pal.fg3)).font_weight(FontWeight::NORMAL).child(hint)))
            .child(glyph("chevron-down", 12., c(pal.fg3)))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.crew.pop = if open { None } else { Some(id) };
                cx.notify();
            }));
        if open {
            let mut menu = div()
                .id(SharedString::from(format!("{id}-menu")))
                .min_w(px(190.))
                .p(px(5.))
                .flex()
                .flex_col()
                .rounded(px(13.))
                .bg(c(pal.raised))
                .border_1()
                .border_color(ca(pal.fg, 0.1))
                .shadow(lift(Lift::Card, pal))
                .occlude()
                .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                    this.crew.pop = None;
                    cx.notify();
                }));
            for (i, (name, hint, on)) in choices.into_iter().enumerate() {
                if name.is_empty() {
                    menu = menu.child(div().h(px(22.)).px(px(9.)).pt(px(6.)).text_size(px(11.)).text_color(c(pal.fg3)).child(hint));
                    continue;
                }
                menu = menu.child(
                    div()
                        .id((id, i))
                        .h(px(28.))
                        .px(px(9.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .rounded(px(9.))
                        .cursor_pointer()
                        .whitespace_nowrap()
                        .text_size(px(12.5))
                        .font_weight(FontWeight::NORMAL)
                        .text_color(if on { c(pal.fg) } else { c(pal.fg2) })
                        .when(on, |d| d.bg(ca(pal.fg, 0.08)))
                        .hover(|d| d.bg(ca(pal.fg, 0.1)))
                        .aria_label(name.clone())
                        .aria_selected(on)
                        .child(div().flex_1().child(name))
                        .when(!hint.is_empty(), |d| d.child(div().text_size(px(12.)).text_color(c(pal.fg3)).child(hint)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.crew.pop = None;
                            go(this, i, cx);
                            cx.notify();
                        }))
                        .test_support(),
                );
            }
            pill = pill.child(deferred(div().absolute().top(px(34.)).right_0().child(menu.test_support())).with_priority(4));
        }
        pill.test_support().into_any_element()
    }
}
