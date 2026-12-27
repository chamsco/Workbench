//! What a subscription has left, over time. The coding CLIs say how much of each quota window is
//! used: Claude Code on every turn Cauldron runs, Codex in its own logs. Claude's are kept here
//! (`limits.jsonl` in the data folder), because no log of its own has them. Nothing is estimated
//! but the way ahead, and that only from how fast the window went down.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::Value;

const MIN: u64 = 60_000;
/// How long readings are kept.
const KEEP: u64 = 35 * 24 * 60 * MIN;
/// Two resets closer than this are the same window: the CLIs round the time differently.
const SAME: u64 = 15 * 60;

/// How much of one window was used at one time.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Reading {
    /// Unix ms.
    pub at: u64,
    pub provider: String,
    /// The account's id, or empty for the machine's own login.
    #[serde(default)]
    pub login: String,
    /// The window's length in minutes: 300 is the session, 10080 the week.
    pub minutes: u64,
    /// Percent; past 100 when the window ran over.
    pub used: f64,
    /// Unix seconds.
    pub resets_at: u64,
}

pub const SESSION: u64 = 300;
pub const WEEK: u64 = 10_080;

fn path() -> PathBuf {
    crate::prefs::Prefs::data_dir().join("limits.jsonl")
}

/// Keeps what a CLI reported at the end of a turn on `login`.
pub fn note(provider: &str, login: Option<&str>, windows: &[backspace_runner::LimitWindow]) {
    let at = crate::chat::now_ms();
    let new: Vec<Reading> = windows
        .iter()
        .map(|w| Reading { at, provider: provider.into(), login: login.unwrap_or_default().into(), minutes: if w.kind == "five_hour" { SESSION } else { WEEK }, used: w.used, resets_at: w.resets_at })
        .collect();
    note_in(&path(), &new);
}

fn note_in(path: &Path, new: &[Reading]) {
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let old = load_from(path);
    let news: Vec<&Reading> = new.iter().filter(|n| !old.iter().rev().find(|o| (&o.provider, &o.login, o.minutes) == (&n.provider, &n.login, n.minutes)).is_some_and(|o| (o.used - n.used).abs() < 0.05 && o.resets_at == n.resets_at)).collect();
    let line = |r: &Reading| serde_json::to_string(r).map(|s| s + "\n").unwrap_or_default();
    let cut = new.first().map_or(0, |n| n.at.saturating_sub(KEEP));
    if old.first().is_some_and(|o| o.at + 7 * 24 * 60 * MIN < cut) {
        let text: String = old.iter().filter(|o| o.at >= cut).chain(news).map(line).collect();
        let tmp = path.with_extension("tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    } else if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = f.write_all(news.into_iter().map(line).collect::<String>().as_bytes());
    }
}

fn load_from(path: &Path) -> Vec<Reading> {
    std::fs::read_to_string(path).map(|t| t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()).unwrap_or_default()
}

/// Every reading kept, oldest first.
pub fn load() -> Vec<Reading> {
    load_from(&path())
}

/// The windows in a Codex `token_count` event's `rate_limits`.
pub(crate) fn from_codex(at: u64, v: &Value) -> Vec<Reading> {
    // Some models have a quota of their own, under another id: not the plan's.
    if v["limit_id"].as_str().is_some_and(|i| i != "codex") {
        return Vec::new();
    }
    ["primary", "secondary"]
        .iter()
        .filter_map(|k| {
            let w = &v[*k];
            Some(Reading { at, provider: "codex".into(), login: String::new(), minutes: w["window_minutes"].as_u64()?, used: w["used_percent"].as_f64()?, resets_at: w["resets_at"].as_u64()? })
        })
        .collect()
}

/// What Codex said last: the windows in the newest of its logs under `home` that has any.
pub fn codex_now(home: &Path) -> Vec<Reading> {
    let mut dir = home.join(".codex/sessions");
    // Year, month, day: the newest of each.
    for _ in 0..3 {
        let Some(d) = std::fs::read_dir(&dir).ok().and_then(|r| r.flatten().map(|e| e.path()).filter(|p| p.is_dir()).max()) else { break };
        dir = d;
    }
    let mut files: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).collect();
    files.sort();
    files.iter().rev().take(4).filter_map(|(_, p)| crate::usage::read_codex(p, 0)).map(|s| s.limits).find(|l| !l.is_empty()).unwrap_or_default()
}

/// One window of one login, over time.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub provider: String,
    pub login: String,
    pub minutes: u64,
    /// Oldest first, never empty.
    readings: Vec<Reading>,
}

/// Sorts readings into tracks, by provider, login and window.
pub fn tracks(mut all: Vec<Reading>) -> Vec<Track> {
    all.sort_by_key(|r| r.at);
    let mut out: Vec<Track> = Vec::new();
    for r in all {
        match out.iter_mut().find(|t| (&t.provider, &t.login, t.minutes) == (&r.provider, &r.login, r.minutes)) {
            Some(t) => t.readings.push(r),
            None => out.push(Track { provider: r.provider.clone(), login: r.login.clone(), minutes: r.minutes, readings: vec![r] }),
        }
    }
    out.sort_by(|a, b| (&a.provider, &a.login, a.minutes).cmp(&(&b.provider, &b.login, b.minutes)));
    out
}

impl Track {
    pub fn last(&self) -> &Reading {
        &self.readings[self.readings.len() - 1]
    }

    /// The readings of the window that `r` is in.
    fn window(&self, r: &Reading) -> impl Iterator<Item = &Reading> {
        let end = r.resets_at;
        self.readings.iter().filter(move |x| x.resets_at.abs_diff(end) < SAME)
    }

    /// Percent used at `t` in the window of `r`: a line from its start through the readings, flat
    /// after the last.
    fn used_at(&self, r: &Reading, t: u64) -> f64 {
        let start = (r.resets_at * 1000).saturating_sub(self.minutes * MIN);
        let mut before = (start, 0.0);
        for x in self.window(r) {
            if x.at > t {
                let span = x.at.saturating_sub(before.0).max(1) as f64;
                return before.1 + (x.used - before.1) * (t.saturating_sub(before.0) as f64 / span);
            }
            before = (x.at, x.used);
        }
        before.1
    }

    /// Percent left at `t`, up to now. `None` before the first window known; a window that ended
    /// with nothing said since is whole again.
    pub fn left(&self, t: u64) -> Option<f64> {
        let len = self.minutes * MIN;
        let holds = |r: &&Reading| ((r.resets_at * 1000).saturating_sub(len)..r.resets_at * 1000).contains(&t);
        if let Some(r) = self.readings.iter().rev().find(holds) {
            return Some((100.0 - self.used_at(r, t)).clamp(0.0, 100.0));
        }
        self.readings.iter().any(|r| r.resets_at * 1000 <= t).then_some(100.0)
    }

    /// When the window that runs now ends, in ms.
    pub fn resets(&self, now: u64) -> Option<u64> {
        Some(self.last().resets_at * 1000).filter(|r| *r > now)
    }

    /// Percent per hour over the last `hours`, or since the window began if that is later. `None`
    /// when there is no running window, or it is too young to say.
    pub fn rate(&self, now: u64, hours: Option<f64>) -> Option<f64> {
        self.resets(now)?;
        let r = self.last();
        let start = (r.resets_at * 1000).saturating_sub(self.minutes * MIN);
        let from = hours.map_or(start, |h| start.max(now.saturating_sub((h * 3_600_000.0) as u64)));
        let span = now.saturating_sub(from);
        (span >= 10 * MIN).then(|| ((self.used_at(r, now) - self.used_at(r, from)) / (span as f64 / 3_600_000.0)).max(0.0))
    }

    /// Percent left at `t`, past now, at `rate`: down in a line, whole again at each reset.
    pub fn ahead(&self, now: u64, t: u64, rate: f64) -> f64 {
        let left = self.left(now).unwrap_or(100.0);
        let fall = |from: u64| rate * t.saturating_sub(from) as f64 / 3_600_000.0;
        let at = match self.resets(now) {
            Some(r) if t < r => left - fall(now),
            Some(r) => 100.0 - fall(r + (t - r) / (self.minutes * MIN) * (self.minutes * MIN)),
            None => left - fall(now),
        };
        at.clamp(0.0, 100.0)
    }

    /// When it runs out at `rate`, in ms; `None` when the reset comes first.
    pub fn runs_out(&self, now: u64, rate: f64) -> Option<u64> {
        let left = self.left(now)?;
        let end = self.resets(now)?;
        let out = now + (left / rate.max(1e-6) * 3_600_000.0).min(1e15) as u64;
        (out < end).then_some(out)
    }

    /// Percent that would be left now if the window were used evenly.
    pub fn even(&self, now: u64) -> Option<f64> {
        Some((self.resets(now)? - now) as f64 / (self.minutes * MIN) as f64 * 100.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: u64 = 3_600_000;
    /// The session window here runs from hour 100 to hour 105.
    fn read(at: f64, used: f64) -> Reading {
        Reading { at: (at * H as f64) as u64, provider: "claude".into(), login: String::new(), minutes: SESSION, used, resets_at: 105 * 3600 }
    }

    #[test]
    fn a_track_says_what_is_left_how_fast_it_goes_and_when_it_ends() {
        let t = tracks(vec![read(103.0, 60.0), read(101.0, 20.0)]).remove(0);
        let now = 103 * H;
        assert_eq!(t.left(now), Some(40.0));
        assert_eq!(t.left(102 * H), Some(60.0), "between two readings, a line");
        assert_eq!(t.left(99 * H), None, "before anything is known");
        assert_eq!(t.rate(now, Some(2.0)), Some(20.0));
        assert_eq!(t.rate(now, Some(24.0)), Some(20.0), "never from before the window began");
        assert_eq!(t.runs_out(now, 40.0), Some(104 * H));
        assert_eq!(t.runs_out(now, 20.0), None, "the reset comes first");
        assert_eq!((t.ahead(now, 104 * H, 20.0), t.ahead(now, 106 * H, 20.0)), (20.0, 80.0), "whole again at the reset");
        assert_eq!((t.left(106 * H), t.rate(106 * H, None)), (Some(100.0), None), "the window is over");
    }

    #[test]
    fn readings_are_kept_once_and_dropped_when_old() {
        let p = std::env::temp_dir().join(format!("bs-limits-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&p);
        note_in(&p, &[read(101.0, 20.0)]);
        note_in(&p, &[read(102.0, 20.0)]);
        assert_eq!(load_from(&p).len(), 1, "nothing new");
        note_in(&p, &[read(103.0, 30.0)]);
        assert_eq!(load_from(&p).len(), 2);
        note_in(&p, &[read(103.0 + 24.0 * 50.0, 1.0)]);
        assert_eq!(load_from(&p).len(), 1, "fifty days on");
        let _ = std::fs::remove_file(&p);
    }
}
