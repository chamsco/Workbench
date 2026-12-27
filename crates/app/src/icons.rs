//! The workbench's 16px line icons (the same paths as the HTML replica),
//! served to `svg()` from memory under `bs/<name>.svg`. Everything else falls
//! through to gpui-kit's own assets.

use std::borrow::Cow;

use gpui_kit::{AssetSource, Result, SharedString};

const PATHS: &[(&str, &str)] = &[
    (
        "folder",
        r##"<path d="M2 4.6A1.6 1.6 0 0 1 3.6 3h2.9l1.5 1.5h4.4A1.6 1.6 0 0 1 14 6.1v5.3a1.6 1.6 0 0 1-1.6 1.6H3.6A1.6 1.6 0 0 1 2 11.4z"/>"##,
    ),
    (
        "sparkle",
        r##"<path d="M8 1.6 9.3 5.9 13.6 7 9.3 8.3 8 12.6 6.7 8.3 2.4 7l4.3-1.1z" fill="#000" stroke="none"/><circle cx="12.6" cy="12.4" r="1.2" fill="#000" stroke="none"/>"##,
    ),
    (
        "globe",
        r##"<circle cx="8" cy="8" r="5.8"/><path d="M2.2 8h11.6M8 2.2c1.7 1.6 2.6 3.6 2.6 5.8S9.7 12.2 8 13.8M8 2.2C6.3 3.8 5.4 5.8 5.4 8s.9 4.2 2.6 5.8"/>"##,
    ),
    (
        "term",
        r##"<rect x="2" y="3" width="12" height="10" rx="1.6"/><path d="m4.8 6.4 2 1.6-2 1.6M8.4 10h2.8"/>"##,
    ),
    ("plus", r##"<path d="M8 3.2v9.6M3.2 8h9.6"/>"##),
    (
        "home",
        r##"<path d="M2.6 7.2 8 2.8l5.4 4.4v5.6a.8.8 0 0 1-.8.8h-2.8V10H6.2v3.6H3.4a.8.8 0 0 1-.8-.8z"/>"##,
    ),
    (
        "window",
        r##"<rect x="2" y="3" width="12" height="10" rx="1.6"/><path d="M2 6h12"/>"##,
    ),
    (
        "gear",
        r##"<circle cx="8" cy="8" r="2.2"/><path d="M8 1.8v1.8M8 12.4v1.8M1.8 8h1.8M12.4 8h1.8M3.6 3.6l1.3 1.3M11.1 11.1l1.3 1.3M3.6 12.4l1.3-1.3M11.1 4.9l1.3-1.3"/>"##,
    ),
    (
        "sidebar",
        r##"<rect x="2" y="3" width="12" height="10" rx="1.6"/><path d="M6.2 3v10"/>"##,
    ),
    (
        "expand",
        r##"<path d="M9.6 2.6h3.8v3.8M13.4 2.6 9.2 6.8M6.4 13.4H2.6V9.6M2.6 13.4l4.2-4.2"/>"##,
    ),
    (
        "close",
        r##"<path d="m4.4 4.4 7.2 7.2M11.6 4.4l-7.2 7.2"/>"##,
    ),
    (
        "ext",
        r##"<path d="M9.2 2.6h4.2v4.2M13.4 2.6 7.6 8.4M11.6 9.6v3a.8.8 0 0 1-.8.8H3.4a.8.8 0 0 1-.8-.8V5.2a.8.8 0 0 1 .8-.8h3"/>"##,
    ),
    ("back", r##"<path d="M10 3.4 5.4 8l4.6 4.6"/>"##),
    ("fwd", r##"<path d="M6 3.4 10.6 8 6 12.6"/>"##),
    (
        "reload",
        r##"<path d="M13 8a5 5 0 1 1-1.5-3.6M13 2.8v2.6h-2.6"/>"##,
    ),
    ("chev", r##"<path d="m6 3.6 4 4.4-4 4.4"/>"##),
    ("chevd", r##"<path d="m3.6 6 4.4 4 4.4-4"/>"##),
    (
        "ticket",
        r##"<path d="M2.4 4.4h11.2v2.2a1.4 1.4 0 0 0 0 2.8v2.2H2.4V9.4a1.4 1.4 0 0 0 0-2.8z"/>"##,
    ),
    (
        "diagram",
        r##"<rect x="1.8" y="2.6" width="4.6" height="3.4" rx=".8"/><rect x="9.6" y="2.6" width="4.6" height="3.4" rx=".8"/><rect x="5.7" y="10" width="4.6" height="3.4" rx=".8"/><path d="M4.1 6v1.8h7.8V6M8 7.8V10"/>"##,
    ),
    (
        "doc",
        r##"<path d="M4 2.4h5.2L12 5.2v8.4H4z"/><path d="M9 2.4v3h3M6 8.4h4M6 10.8h4"/>"##,
    ),
    (
        "branch",
        r##"<circle cx="4.6" cy="3.6" r="1.4"/><circle cx="4.6" cy="12.4" r="1.4"/><circle cx="11.4" cy="5.6" r="1.4"/><path d="M4.6 5v6M11.4 7c0 2.6-6.8 1.8-6.8 4"/>"##,
    ),
    (
        "sun",
        r##"<circle cx="8" cy="8" r="2.8"/><path d="M8 1.6v1.6M8 12.8v1.6M1.6 8h1.6M12.8 8h1.6M3.5 3.5l1.1 1.1M11.4 11.4l1.1 1.1M3.5 12.5l1.1-1.1M11.4 4.6l1.1-1.1"/>"##,
    ),
    (
        "moon",
        r##"<path d="M12.8 10.2A5.4 5.4 0 0 1 5.8 3.2a5.4 5.4 0 1 0 7 7z"/>"##,
    ),
    (
        "auto",
        r##"<circle cx="8" cy="8" r="5.6"/><path d="M8 2.4v11.2a5.6 5.6 0 0 0 0-11.2z" fill="#000"/>"##,
    ),
    (
        "bksp",
        r##"<path d="M5.2 3.2h7.6a1 1 0 0 1 1 1v7.6a1 1 0 0 1-1 1H5.2L1.8 8z"/><path d="m7.6 6 4 4M11.6 6l-4 4"/>"##,
    ),
    (
        "pc",
        r##"<rect x="2.4" y="3" width="11.2" height="7.6" rx="1.2"/><path d="M1.4 13h13.2"/>"##,
    ),
    (
        "cloud",
        r##"<path d="M4.6 12.4h7a2.8 2.8 0 0 0 .4-5.57A4 4 0 0 0 4.3 6.2a3.1 3.1 0 0 0 .3 6.2z"/>"##,
    ),
    (
        "pin",
        r##"<path d="M6 2.6h4M6.6 2.6v4L4.6 9h6.8l-2-2.4v-4M8 9v4.4"/>"##,
    ),
    (
        "copy",
        r##"<rect x="5.4" y="5.4" width="8" height="8" rx="1.4"/><path d="M10.6 5.4V3.4a.8.8 0 0 0-.8-.8H3.4a.8.8 0 0 0-.8.8v6.4a.8.8 0 0 0 .8.8h2"/>"##,
    ),
    (
        "down",
        r##"<path d="M8 2.6v8M4.6 7.4 8 10.8l3.4-3.4M3 13.4h10"/>"##,
    ),
    ("check", r##"<path d="m3.4 8.4 3 3 6.2-6.6"/>"##),
    // The Crew look's filled marks (shell/crew.rs).
    ("bunny", r##"<path d="M5.2 1.2c1.2 0 1.9 2 2 4.6h1.6c.1-2.6.8-4.6 2-4.6 1.5 0 1.6 3 .6 5.6 1.4 1 2.2 2.3 2.2 3.8 0 2.6-2.5 4.2-5.6 4.2s-5.6-1.6-5.6-4.2c0-1.5.8-2.8 2.2-3.8-1-2.6-.9-5.6.6-5.6z" fill="#000" stroke="none"/>"##),
    ("bars", r##"<path fill-rule="evenodd" d="M4 1.8h8A2.2 2.2 0 0 1 14.2 4v8a2.2 2.2 0 0 1-2.2 2.2H4A2.2 2.2 0 0 1 1.8 12V4A2.2 2.2 0 0 1 4 1.8zM4.4 7v4.6h1.5V7zm2.9-2.4v7h1.5v-7zm2.9 4v3h1.5v-3z" fill="#000" stroke="none"/>"##),
    ("tasks", r##"<path fill-rule="evenodd" d="M4 1.8h8A2.2 2.2 0 0 1 14.2 4v8a2.2 2.2 0 0 1-2.2 2.2H4A2.2 2.2 0 0 1 1.8 12V4A2.2 2.2 0 0 1 4 1.8zM4 5.6l1.5 1.5 2.4-2.6-.8-.8-1.6 1.8-.7-.7zm4.8-.3v1.3h3.4V5.3zM4 10l1.5 1.5L7.9 8.9l-.8-.8-1.6 1.8-.7-.7zm4.8-.3V11h3.4V9.7z" fill="#000" stroke="none"/>"##),
    ("books", r##"<path d="M1.8 3.2a.8.8 0 0 1 .8-.8h2.2a.8.8 0 0 1 .8.8v9.8a.8.8 0 0 1-.8.8H2.6a.8.8 0 0 1-.8-.8zM6.4 3.2a.8.8 0 0 1 .8-.8h1.4a.8.8 0 0 1 .8.8v9.8a.8.8 0 0 1-.8.8H7.2a.8.8 0 0 1-.8-.8zM10.1 4.4l2-.6 2.5 9-2 .6z" fill="#000" stroke="none"/>"##),
    ("robot", r##"<path fill-rule="evenodd" d="M7.3 1.4h1.4v2.2H12A2.2 2.2 0 0 1 14.2 5.8v5.8A2.2 2.2 0 0 1 12 13.8H4a2.2 2.2 0 0 1-2.2-2.2V5.8A2.2 2.2 0 0 1 4 3.6h3.3zM4.6 7v2.6h1.7V7zm5.1 0v2.6h1.7V7z" fill="#000" stroke="none"/>"##),
    ("screen", r##"<path d="M3.6 2.8h8.8a.9.9 0 0 1 .9.9v6.6H2.7V3.7a.9.9 0 0 1 .9-.9zM1.2 11.2h13.6v.8a1.2 1.2 0 0 1-1.2 1.2H2.4A1.2 1.2 0 0 1 1.2 12z" fill="#000" stroke="none"/>"##),
    ("dir", r##"<path d="M1.8 4.4A1.6 1.6 0 0 1 3.4 2.8h2.8l1.6 1.6h4.8A1.6 1.6 0 0 1 14.2 6v5.6a1.6 1.6 0 0 1-1.6 1.6H3.4a1.6 1.6 0 0 1-1.6-1.6z" fill="#000" stroke="none"/>"##),
    ("shell", r##"<path fill-rule="evenodd" d="M3.8 2.4h8.4a2 2 0 0 1 2 2v7.2a2 2 0 0 1-2 2H3.8a2 2 0 0 1-2-2V4.4a2 2 0 0 1 2-2zM4 6l2 2-2 2 .9.9L7.8 8 4.9 5.1zm4.2 3.8V11H12V9.8z" fill="#000" stroke="none"/>"##),
    ("talk", r##"<path fill-rule="evenodd" d="M4 2.4h8a2.6 2.6 0 0 1 2.6 2.6v4A2.6 2.6 0 0 1 12 11.6H7.4L3.4 14v-2.5A2.6 2.6 0 0 1 1.4 9V5A2.6 2.6 0 0 1 4 2.4zM4.4 6.2v1.6H6V6.2zm2.8 0v1.6h1.6V6.2zm2.8 0v1.6h1.6V6.2z" fill="#000" stroke="none"/>"##),
    ("page", r##"<path fill-rule="evenodd" d="M4.4 1.8h4.8l3.6 3.6v7.2a1.6 1.6 0 0 1-1.6 1.6H4.4a1.6 1.6 0 0 1-1.6-1.6V3.4a1.6 1.6 0 0 1 1.6-1.6zM5 7.4v1.2h5.6V7.4zm0 2.8v1.2h5.6v-1.2z" fill="#000" stroke="none"/>"##),
    ("turn", r##"<path fill-rule="evenodd" d="M8 1.4a6.6 6.6 0 1 1 0 13.2A6.6 6.6 0 0 1 8 1.4zM4.6 7.6l1.2.2a2.3 2.3 0 0 1 3.9-1.3l-1 1h2.7V4.8l-.9.9a3.5 3.5 0 0 0-5.9 1.9zm6.8.8-1.2-.2a2.3 2.3 0 0 1-3.9 1.3l1-1H4.6v2.7l.9-.9a3.5 3.5 0 0 0 5.9-1.9z" fill="#000" stroke="none"/>"##),
];

pub fn path(name: &str) -> SharedString {
    format!("bs/{name}.svg").into()
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        // The bunny's two layers (shell/brand.rs), each one colour so `svg()` can tint it.
        match path {
            "brand/bunny-plain.svg" => return Ok(Some(Cow::Borrowed(include_bytes!("../assets/brand/bunny-plain.svg")))),
            "brand/bunny-belly.svg" => return Ok(Some(Cow::Borrowed(include_bytes!("../assets/brand/bunny-belly.svg")))),
            _ => {}
        }
        if let Some(name) = path
            .strip_prefix("bs/")
            .and_then(|p| p.strip_suffix(".svg"))
        {
            let Some((_, body)) = PATHS.iter().find(|(n, _)| *n == name) else {
                return Ok(None);
            };
            let svg = format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="none" stroke="#000" stroke-width="1.35" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"##
            );
            return Ok(Some(Cow::Owned(svg.into_bytes())));
        }
        // The default bundle holds only the icons gpui-kit's own components use; the shell's
        // Lucide names (gauge, pin, terminal, ...) live in the full catalog.
        gpui_kit::assets::Assets.load(path).or_else(|_| gpui_kit::assets::AllAssets.load(path))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every Lucide icon the Cauldron shell draws must resolve, or it renders as an empty box.
    #[test]
    fn every_shell_icon_loads() {
        let used = [
            "folder", "calendar", "bot", "gauge", "brain", "layout-grid", "pin", "palette", "diff",
            "search", "plus", "settings", "panel-left", "terminal", "columns-2", "minus", "square", "x", "square-pen", "chevron-left", "chevron-right", "code", "circle-alert", "arrow-up", "flask-conical", "chevron-down", "monitor",
            "globe", "files", "git-pull-request", "link", "smartphone", "maximize-2", "panel-bottom", "panel-right",
            "git-branch", "activity", "clock-fading", "message-square", "database", "shield", "clipboard-list", "laptop", "git-fork", "github", "cloud", "refresh-cw", "file", "folder-open", "pencil", "check-check", "pin-off", "archive", "archive-restore", "trash", "external-link", "corner-down-right", "play", "pause", "bell", "clock", "moon", "mouse-pointer-2", "hand", "type", "sticky-note", "move-up-right", "eraser", "layout-dashboard", "image", "git-commit-horizontal", "workflow", "book-open", "list-filter", "loader", "circle-check", "circle", "sparkles", "list-checks", "check", "chevron-up", "circle-question-mark", "chevron-left",
        ];
        let missing: Vec<_> = used
            .iter()
            .filter(|n| !matches!(Assets.load(&format!("icons/{n}.svg")), Ok(Some(_))))
            .collect();
        assert!(missing.is_empty(), "icons that do not load: {missing:?}");
    }
}
