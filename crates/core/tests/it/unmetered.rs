//! M1 hardening, F4: no model call leaves this process without saying how it
//! is metered. A call is either `Granted` (a reservation from the gateway) or
//! `Unmetered` for one of a short, closed list of reasons, each written down in
//! docs/cauldron/M1-BUDGET-BOUNDARIES.md. This scans the sources, so a new
//! unmetered call has to be added to the list below on purpose, in review.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Every `Unmetered::<Reason>` use outside gateway.rs: the file it is in and why.
const DECLARED: [(&str, &str); 3] = [
    ("chat.rs", "AgentChat"),
    ("cloud.rs", "CloudChatServer"),
    ("router.rs", "JevRouter"),
];

fn crates_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

fn sources() -> Vec<(PathBuf, String)> {
    let mut files = vec![];
    for c in std::fs::read_dir(crates_dir()).unwrap().flatten() {
        rust_files(&c.path().join("src"), &mut files);
    }
    files.sort();
    files.into_iter().map(|p| { let t = std::fs::read_to_string(&p).unwrap(); (p, t) }).collect()
}

fn name(p: &Path) -> String {
    p.file_name().unwrap().to_string_lossy().into_owned()
}

#[test]
fn unmetered_is_only_used_where_declared() {
    let mut found: Vec<(String, String)> = vec![];
    for (p, text) in sources() {
        if name(&p) == "gateway.rs" {
            continue;
        }
        let mut rest = text.as_str();
        while let Some(i) = rest.find("Unmetered::") {
            rest = &rest[i + "Unmetered::".len()..];
            let reason: String = rest.chars().take_while(|c| c.is_alphanumeric()).collect();
            found.push((name(&p), reason));
        }
    }
    found.sort();
    found.dedup();
    let mut want: Vec<(String, String)> = DECLARED.iter().map(|(f, r)| (f.to_string(), r.to_string())).collect();
    want.sort();
    assert_eq!(found, want, "an unmetered call was added or removed without updating the declared list");
}

#[test]
fn every_place_that_sends_a_model_call_carries_an_authorization() {
    let mut seen = 0;
    for (p, text) in sources() {
        for needle in ["provider::complete(", "backspace_runner::run(", "run_cli_turn("] {
            for (i, _) in text.match_indices(needle) {
                let line_start = text[..i].rfind('\n').map_or(0, |n| n + 1);
                let line = &text[line_start..text[i..].find('\n').map_or(text.len(), |n| i + n)];
                if line.contains("fn run_cli_turn(") || line.trim_start().starts_with("//") {
                    continue; // the definition, or a mention in a comment
                }
                seen += 1;
                let window = &text[i..(i + 700).min(text.len())];
                assert!(
                    window.to_ascii_lowercase().contains("authorization"),
                    "{}: `{needle}` at byte {i} does not pass an Authorization:\n{window}",
                    p.display()
                );
            }
        }
    }
    assert!(seen >= 5, "expected the five known call sites, found {seen}");
}

/// Every `.post(` in the non-test source of the library crates, by `crate/file`.
fn posts() -> BTreeMap<String, usize> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf();
    let mut found = BTreeMap::new();
    for c in std::fs::read_dir(&crates).unwrap().flatten() {
        let name = c.file_name().to_string_lossy().into_owned();
        if name == "tauri-app" || name == "app" {
            continue;
        }
        let mut files = vec![];
        rust_files(&c.path().join("src"), &mut files);
        for f in files {
            let text = std::fs::read_to_string(&f).unwrap();
            // Production code only: what follows `#[cfg(test)]` is tests.
            let prod = text.split("#[cfg(test)]").next().unwrap();
            let n = prod.matches(".post(").count();
            if n > 0 {
                found.insert(format!("{name}/{}", f.file_name().unwrap().to_string_lossy()), n);
            }
        }
    }
    found
}

/// Every file that sends an HTTP request, and what it sends. A new one has to be added here, in
/// review, with a row in the boundaries document if it is a model call.
const POSTS: [(&str, &str); 13] = [
    ("core/provider.rs", "a model call: API agent turns, reserved by the gateway (row: API agent turn)"),
    ("core/router.rs", "a model call: the Jev router (row: JevRouter's own model)"),
    ("core/chat.rs", "a model call: AgentChat's Backspace Cloud route (row: AgentChat)"),
    ("core/cloud.rs", "the Backspace Cloud account API (sign-up, plan); the chat server is row: CloudChatServer"),
    ("core/trace.rs", "trace export; not a model call"),
    ("core/remote.rs", "the protocol to a remote machine's harness; not a model call here (row: remote machine)"),
    ("core/decide.rs", "a model call: browser_task's fast loop, Jev or a local model (row: browser_task's decision model)"),
    ("core/model_gateway.rs", "the model server on :7422 forwarding a caller's request to a local or connected runtime (row: The model server on :7422)"),
    ("core/model_engine.rs", "Ollama's /api/pull, to download a model; not a model call"),
    ("core/board.rs", "the local bridge a CLI agent's `backspace msg` posts to; not a model call"),
    ("runner/lib.rs", "Ollama and OpenAI-compatible targets, reached only through provider::run_target and backspace_runner::run, which unmetered.rs scans"),
    ("runner/a2a.rs", "an A2A agent target, the same way"),
    ("runner/opencode.rs", "the OpenCode CLI's own server on 127.0.0.1, started for one coding-CLI turn: the same CLI turn as `opencode run` was, reached the same way"),
];

#[test]
fn every_place_that_posts_over_http_is_a_model_call_with_a_row_or_is_listed_as_not_one() {
    let found = posts();
    let want: Vec<&str> = POSTS.iter().map(|(f, _)| *f).collect();
    let got: Vec<&str> = found.keys().map(String::as_str).collect();
    assert_eq!(got, {
        let mut w = want.clone();
        w.sort();
        w
    }, "a file sends HTTP requests that this list does not know about, or one on the list no longer does: add it with what it sends");
}
