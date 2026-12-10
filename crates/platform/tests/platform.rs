//! Platform services (PRD §3): the bus, and the rule that the
//! platform depends on no app.

use cauldron_platform::events::{Bus, Event, Kind};

fn ev(kind: Kind, source: &str, title: &str) -> Event {
    Event { app: "code".into(), source: source.into(), kind, title: title.into(), body: String::new(), at: 1 }
}

#[test]
fn every_subscriber_gets_each_event_and_a_dropped_one_is_forgotten() {
    let bus = Bus::default();
    let a = bus.subscribe();
    let b = bus.subscribe();
    assert_eq!(bus.publish(ev(Kind::Delivered, "fam-1", "Delivered")), 2);
    assert_eq!(a.try_recv().unwrap().title, "Delivered");
    assert_eq!(b.try_recv().unwrap().kind, Kind::Delivered);
    drop(b);
    assert_eq!(bus.publish(ev(Kind::Info, "fam-1", "x")), 1, "a dropped subscriber is not counted");
}

#[test]
fn the_platform_depends_on_no_app() {
    let toml = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    assert!(!toml.contains("path ="), "the platform crate takes no workspace crate as a dependency:\n{toml}");
    for app in ["backspace-core", "backspace-cli", "backspace", "cauldron-decision"] {
        assert!(!toml.lines().any(|l| l.trim_start().starts_with(&format!("{app} ")) || l.trim_start().starts_with(&format!("{app}="))), "{app}");
    }
}
