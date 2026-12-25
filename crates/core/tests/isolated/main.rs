//! Tests that need a home folder with no Backspace settings in it. They share one, set once for
//! the process. A test that writes settings into the home folder needs its own binary.

mod jev_settlement;
mod jev_unknown_cost;
mod policy_integrity;
mod router_budget;
mod routing_policy;

/// Points HOME and Backspace's data at an empty folder, and gives Jev a key.
fn env() {
    static ENV: std::sync::Once = std::sync::Once::new();
    ENV.call_once(|| {
        let home = std::env::temp_dir().join(format!("bs-isolated-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        std::env::set_var("HOME", &home);
        std::env::set_var("USERPROFILE", &home);
        std::env::set_var("BACKSPACE_DATA", home.join("data"));
        std::env::remove_var("BACKSPACE_CONFIG");
        std::env::set_var("BS_JEV_TEST_KEY", "test-key");
    });
}
