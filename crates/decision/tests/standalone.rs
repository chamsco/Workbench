//! The engine works for a host that is not Cauldron (PRD §2.2 rule 3-4).

#[test]
fn the_engine_has_no_path_dependencies() {
    let manifest = include_str!("../Cargo.toml");
    assert!(!manifest.contains("path ="), "cauldron-decision must stay independently buildable: {manifest}");
}
