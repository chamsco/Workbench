//! M1 hardening, F2: the input bound is read off the request that is sent, in
//! bytes, with allowances for what the provider adds, and Anthropic input is
//! priced at its cache-write rate. No tokenizer is available here, so these
//! tests check the properties the bound is built to have (never below the
//! body's bytes, grows with messages and tools), not agreement with a real
//! tokenizer.

use backspace_core::config::{ModelSpec, ProviderConfig, ProviderKind};
use backspace_core::effort::Effort;
use backspace_core::gateway::{input_bound, BudgetLine, Gateway, PolicyConfig, Role};
use backspace_core::provider::{self, Message, Request, ToolDef};
use serde_json::json;

fn model() -> ModelSpec {
    ModelSpec {
        id: "m".into(),
        provider: "p".into(),
        model: None,
        tier: 1,
        description: String::new(),
        input_usd_per_mtok: 10.0,
        output_usd_per_mtok: 20.0,
        max_output_tokens: 1000,
        efforts: vec![],
        class: None,
    }
}

fn provider_of(kind: ProviderKind) -> ProviderConfig {
    ProviderConfig { kind, base_url: "http://127.0.0.1:1".into(), api_key_env: String::new(), cli: None }
}

fn prepared(kind: ProviderKind, system: &str, user: &str, tools: &[ToolDef]) -> provider::Prepared {
    let (p, m) = (provider_of(kind), model());
    let msgs = [Message::user_text(user)];
    provider::prepare(&Request { provider: &p, model: &m, effort: Effort::High, system, messages: &msgs, tools, advisor: None }).unwrap()
}

#[test]
fn long_tool_schemas_are_counted_from_the_wire_body() {
    let tools: Vec<ToolDef> = (0..60)
        .map(|i| ToolDef {
            name: provider::leak(&format!("tool_{i}")),
            description: provider::leak(&"Does something quite specific. ".repeat(40)),
            schema: json!({"type": "object", "properties": (0..25).map(|j| (format!("field_{j}"), json!({"type": "string", "description": "x".repeat(60)}))).collect::<serde_json::Map<_, _>>()}),
        })
        .collect();
    for kind in [ProviderKind::Openai, ProviderKind::Anthropic] {
        let bare = prepared(kind, "s", "hi", &[]);
        let with = prepared(kind, "s", "hi", &tools);
        assert_eq!(with.tools, 60);
        let schema_bytes: usize = tools.iter().map(|t| t.schema.to_string().len() + t.description.len()).sum();
        let (b0, b1) = (input_bound(bare.bytes.len(), bare.messages, bare.tools), input_bound(with.bytes.len(), with.messages, with.tools));
        assert!(b1 >= b0 + schema_bytes as u64, "{kind:?}: {b0} -> {b1}, the schemas alone are {schema_bytes} bytes");
    }
}

#[test]
fn the_allowances_grow_with_messages_and_tools_and_are_not_zero() {
    let base = input_bound(1000, 2, 3);
    assert!(base > 1000, "something is allowed for what the provider adds around the body: {base}");
    assert!(input_bound(1000, 3, 3) > base, "per message");
    assert!(input_bound(1000, 2, 4) > base, "per tool");
    assert!(input_bound(0, 0, 0) > 0, "an empty request is not free");
}

#[test]
fn the_system_prompt_counts_as_a_message_for_both_wire_formats() {
    for kind in [ProviderKind::Openai, ProviderKind::Anthropic] {
        let p = prepared(kind, "system text", "user text", &[]);
        assert_eq!(p.messages, 2, "{kind:?}: the system prompt and one user message");
    }
}

#[test]
fn the_prepared_bytes_are_the_body() {
    let p = prepared(ProviderKind::Anthropic, "s", "hello", &[]);
    assert_eq!(serde_json::from_slice::<serde_json::Value>(&p.bytes).unwrap(), p.body);
    assert!(p.url.ends_with("/v1/messages"));
}

// --------------------------------------------------------------------- price

#[test]
fn a_call_that_fits_at_the_listed_price_can_be_refused_at_the_cache_write_price() {
    let g = Gateway::new(PolicyConfig::default());
    let m = model();
    // A million prompt tokens at $10 per million is $10, or $12.50 as a cache write.
    let line = |remaining: f64| vec![BudgetLine { label: "project".into(), limit_usd: Some(remaining), limit_tokens: None, spent_usd: 0.0, spent_tokens: 0 }];
    assert!(g.authorize_call_priced(Role::Execution, &m, 1_000_000, 1.0, &line(10.5)).is_ok());
    let e = g.authorize_call_priced(Role::Execution, &m, 1_000_000, 1.25, &line(10.5)).unwrap_err().to_string();
    assert!(e.contains("budget"), "{e}");
    assert!(g.authorize_call_priced(Role::Execution, &m, 1_000_000, 1.25, &line(12.6)).is_ok());
    // authorize_call keeps meaning "listed price".
    assert_eq!(
        g.authorize_call(Role::Execution, &m, 1_000, &line(5.0)).unwrap(),
        g.authorize_call_priced(Role::Execution, &m, 1_000, 1.0, &line(5.0)).unwrap()
    );
}
