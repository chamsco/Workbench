//! One binary for the integration tests that leave the process environment alone. Each file in
//! `tests/` is linked against all of core on its own, and that linking was most of the CI wait, so
//! a new test file goes here as a module.
//!
//! Its own binary is only for a test that sets environment variables another test reads
//! (`BACKSPACE_CLI_PATH`, `BACKSPACE_PREFS`): those cannot share a process.
//!
//! One file: `cargo test -p backspace-core --test it planning::`

mod advisor_policy;
mod budget_bound;
mod budget_e2e;
mod budget_reservation;
mod bya;
mod changes;
mod decision;
mod deliver;
mod eval;
mod familiar;
mod files_listing;
mod folders;
mod gateway;
mod gateway_e2e;
mod handoff;
mod intake;
mod keyword_length_ablation;
mod ladder;
mod max_project_tokens;
mod memory_graph;
mod metrics;
mod metrics_e2e;
mod model_class_policy;
mod planning;
mod rampart;
mod receipts;
mod router_eval_v2;
mod router_policy;
mod unmetered;
mod usage_tools;
