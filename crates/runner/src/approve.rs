//! What a CLI wants to do and may not do alone. Claude Code asks over its own pipe
//! (`--permission-prompt-tool stdio`) and waits; whoever shows the question answers it here.

use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::{json, Value};
use tokio::sync::mpsc::UnboundedSender;

/// The answer to one question: yes (`true`: and to the rules it offered, for the rest of the run),
/// or no and what to tell the CLI.
type Answer = Result<bool, String>;

static WAITING: Mutex<Option<HashMap<String, UnboundedSender<(String, Answer)>>>> = Mutex::new(None);

/// Answers a question; false when nobody waits for it any more.
pub fn answer(id: &str, a: Answer) -> bool {
    let tx = WAITING.lock().unwrap().as_mut().and_then(|w| w.remove(id));
    tx.is_some_and(|tx| tx.send((id.into(), a)).is_ok())
}

/// The rules a request offers to allow for good.
fn offered(r: &Value) -> impl Iterator<Item = &Value> {
    r["permission_suggestions"].as_array().into_iter().flatten().filter(|s| s["type"] == "addRules" && s["behavior"] == "allow")
}

/// The questions of one run. Dropping it (the run ended or was stopped) forgets them.
pub(crate) struct Open {
    tx: UnboundedSender<(String, Answer)>,
    /// Each question's request, as the CLI sent it.
    inputs: HashMap<String, Value>,
}

impl Open {
    pub(crate) fn new(tx: UnboundedSender<(String, Answer)>) -> Self {
        Self { tx, inputs: HashMap::new() }
    }

    /// Reads a `control_request`; the event to show it, if it is a question for the user.
    pub(crate) fn ask(&mut self, v: &Value) -> Option<crate::Event> {
        let (id, r) = (v["request_id"].as_str()?, &v["request"]);
        if r["subtype"] != "can_use_tool" {
            return None;
        }
        WAITING.lock().unwrap().get_or_insert_default().insert(id.into(), self.tx.clone());
        self.inputs.insert(id.into(), r.clone());
        let rules = offered(r)
            .flat_map(|s| s["rules"].as_array().into_iter().flatten())
            .map(|r| format!("{}({})", r["toolName"].as_str().unwrap_or_default(), r["ruleContent"].as_str().unwrap_or_default()))
            .collect();
        Some(crate::Event::Ask { id: id.into(), name: r["tool_name"].as_str().unwrap_or("tool").into(), input: crate::tool_input(&r["input"], 4000), rules })
    }

    /// The CLI's line for an answer; None when it took the question back.
    pub(crate) fn reply(&mut self, id: &str, a: Answer) -> Option<String> {
        let r = self.inputs.remove(id)?;
        let response = match a {
            Ok(false) => json!({ "behavior": "allow", "updatedInput": r["input"] }),
            // Kept to this run: the CLI would write them to the project's settings otherwise.
            Ok(true) => {
                let keep: Vec<Value> = offered(&r)
                    .cloned()
                    .map(|mut s| {
                        s["destination"] = "session".into();
                        s
                    })
                    .collect();
                json!({ "behavior": "allow", "updatedInput": r["input"], "updatedPermissions": keep })
            }
            Err(why) => json!({ "behavior": "deny", "message": why }),
        };
        Some(format!("{}\n", json!({ "type": "control_response", "response": { "subtype": "success", "request_id": id, "response": response } })))
    }

    /// The CLI took a question back.
    pub(crate) fn cancel(&mut self, id: &str) -> bool {
        if let Some(w) = WAITING.lock().unwrap().as_mut() {
            w.remove(id);
        }
        self.inputs.remove(id).is_some()
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        if let Some(w) = WAITING.lock().unwrap().as_mut() {
            w.retain(|id, _| !self.inputs.contains_key(id));
        }
    }
}
