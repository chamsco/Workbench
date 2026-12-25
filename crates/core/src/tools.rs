//! Pi's four tools: read, write, edit, bash. Everything else an agent needs it
//! can do through bash. Paths are resolved inside the project workspace.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};

use crate::provider::ToolDef;

const MAX_OUTPUT: usize = 30_000;

pub fn file_tools() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "read",
            description: "Read a text file in the workspace. Optional 1-based line offset and line limit.",
            schema: json!({"type": "object", "properties": {
                "path": {"type": "string"},
                "offset": {"type": "integer"},
                "limit": {"type": "integer"}
            }, "required": ["path"]}),
        },
        ToolDef {
            name: "write",
            description: "Create or overwrite a file in the workspace with the given content. Creates parent directories.",
            schema: json!({"type": "object", "properties": {
                "path": {"type": "string"},
                "content": {"type": "string"}
            }, "required": ["path", "content"]}),
        },
        ToolDef {
            name: "edit",
            description: "Replace one exact, unique occurrence of old_text with new_text in a workspace file.",
            schema: json!({"type": "object", "properties": {
                "path": {"type": "string"},
                "old_text": {"type": "string"},
                "new_text": {"type": "string"}
            }, "required": ["path", "old_text", "new_text"]}),
        },
        ToolDef {
            name: "bash",
            description: "Run a bash command with the workspace as the working directory. Returns combined stdout/stderr and exit code.",
            schema: json!({"type": "object", "properties": {
                "command": {"type": "string"}
            }, "required": ["command"]}),
        },
    ]
}

#[derive(Clone)]
pub struct Workspace {
    pub root: PathBuf,
    pub bash_timeout: Duration,
    /// The sandbox its commands run in (M6); None runs them as they are.
    pub jail: Option<std::sync::Arc<crate::sandbox::Jail>>,
}

/// The bash agents run. On Windows a bare `bash` resolves to System32's WSL
/// launcher before PATH, which would run the agent in Linux on a translated
/// path; prefer Git for Windows' bash.
fn bash() -> &'static std::path::Path {
    static BASH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    BASH.get_or_init(|| {
        #[cfg(windows)]
        {
            let not_wsl = |p: &std::path::PathBuf| {
                let l = p.to_string_lossy().to_lowercase();
                !l.contains(r"\system32\") && !l.contains(r"\windowsapps\")
            };
            if let Some(p) = crate::harnesses::search_path()
                .iter()
                .map(|d| d.join("bash.exe"))
                .find(|p| p.is_file() && not_wsl(p))
            {
                return p;
            }
            let git = std::path::PathBuf::from(r"C:\Program Files\Git\bin\bash.exe");
            if git.is_file() {
                return git;
            }
        }
        "bash".into()
    })
}

impl Workspace {
    pub fn new(root: PathBuf, bash_timeout: Duration) -> Self {
        Workspace { root, bash_timeout, jail: None }
    }

    pub fn jailed(mut self, jail: std::sync::Arc<crate::sandbox::Jail>) -> Self {
        self.jail = Some(jail);
        self
    }

    /// Resolve `p` under the root and refuse anything that escapes, by name
    /// (`..`, an absolute path elsewhere) or through a symlink that leaves the
    /// workspace. Bash can still leave the workspace; this guards the file
    /// tools only, and it checks at the moment of the call (a link made
    /// between the check and the open is not caught, and would take a second
    /// process; bash reaches further than that anyway).
    pub fn resolve(&self, p: &str) -> Result<PathBuf> {
        let out = self.resolve_lexical(p)?;
        self.refuse_symlink_escape(&out, p)?;
        Ok(out)
    }

    /// Every component of `path` that already exists and is a symlink must
    /// resolve to somewhere inside the root. A dangling link is refused too:
    /// writing through it would create a file at its target, wherever that is.
    /// Parts that do not exist yet cannot be followed, so they are not checked.
    fn refuse_symlink_escape(&self, path: &Path, asked: &str) -> Result<()> {
        let root = self.root.canonicalize().unwrap_or_else(|_| self.root.clone());
        let rel = path.strip_prefix(&self.root).unwrap_or(path);
        let mut cur = self.root.clone();
        for c in rel.components() {
            cur.push(c);
            let meta = match std::fs::symlink_metadata(&cur) {
                Ok(m) => m,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
                Err(e) => bail!("cannot check {asked}: {e}"),
            };
            if meta.file_type().is_symlink() {
                let real = cur
                    .canonicalize()
                    .map_err(|_| anyhow!("{asked} goes through a symlink that does not resolve, so it is refused"))?;
                if !real.starts_with(&root) {
                    bail!("{asked} goes through a symlink that leaves the workspace, so it is refused");
                }
            }
        }
        Ok(())
    }

    /// The path `p` names under the root, worked out by name alone.
    fn resolve_lexical(&self, p: &str) -> Result<PathBuf> {
        let rel = Path::new(p);
        let rel = rel.strip_prefix(&self.root).unwrap_or(rel);
        if rel.is_absolute() {
            bail!("absolute path outside workspace: {p}");
        }
        let mut out = self.root.clone();
        let mut depth = 0usize;
        for c in rel.components() {
            match c {
                Component::Normal(s) => {
                    out.push(s);
                    depth += 1;
                }
                Component::ParentDir => {
                    if depth == 0 {
                        bail!("path escapes workspace: {p}");
                    }
                    out.pop();
                    depth -= 1;
                }
                Component::CurDir => {}
                _ => bail!("unsupported path: {p}"),
            }
        }
        Ok(out)
    }

    /// The project's policy lives in `backspace.toml` at the workspace root.
    /// An agent must not be able to widen its own allowlists or budgets by
    /// writing it, in this checkout or in a worker's worktree. (`bash` is not
    /// sandboxed until M6; the running gateway keeps the policy it opened
    /// with either way.)
    fn refuse_policy_file(&self, path: &Path) -> Result<()> {
        let rel = path.strip_prefix(&self.root).unwrap_or(path);
        if rel.as_os_str().eq_ignore_ascii_case("backspace.toml") {
            bail!("backspace.toml is protected: the project policy lives there and only you can change it");
        }
        Ok(())
    }

    pub async fn run(&self, name: &str, input: &Value) -> Result<String> {
        let s = |k: &str| {
            input[k]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| anyhow!("missing string argument `{k}`"))
        };
        match name {
            "read" => {
                let path = self.resolve(&s("path")?)?;
                let text = tokio::fs::read_to_string(&path).await?;
                let offset = input["offset"].as_u64().unwrap_or(1).max(1) as usize;
                let limit = input["limit"]
                    .as_u64()
                    .map(|l| l as usize)
                    .unwrap_or(usize::MAX);
                let body: Vec<&str> = text.lines().skip(offset - 1).take(limit).collect();
                Ok(cap(body.join("\n")))
            }
            "write" => {
                let path = self.resolve(&s("path")?)?;
                self.refuse_policy_file(&path)?;
                if let Some(parent) = path.parent() {
                    tokio::fs::create_dir_all(parent).await?;
                }
                let content = s("content")?;
                tokio::fs::write(&path, &content).await?;
                Ok(format!(
                    "wrote {} bytes to {}",
                    content.len(),
                    self.rel(&path)
                ))
            }
            "edit" => {
                let path = self.resolve(&s("path")?)?;
                self.refuse_policy_file(&path)?;
                let (old, new) = (s("old_text")?, s("new_text")?);
                let text = tokio::fs::read_to_string(&path).await?;
                match text.matches(&old).count() {
                    0 => bail!("old_text not found in {}", self.rel(&path)),
                    1 => {}
                    n => bail!(
                        "old_text matches {n} times in {}; include more context",
                        self.rel(&path)
                    ),
                }
                tokio::fs::write(&path, text.replacen(&old, &new, 1)).await?;
                Ok(format!("edited {}", self.rel(&path)))
            }
            "list" => {
                let path = self.resolve(input["path"].as_str().unwrap_or("."))?;
                let mut dir = tokio::fs::read_dir(&path).await?;
                let mut names = Vec::new();
                while let Some(e) = dir.next_entry().await? {
                    let name = e.file_name().to_string_lossy().into_owned();
                    // Our own folder and git's are not the project.
                    if name == ".git" || name == ".backspace" {
                        continue;
                    }
                    let is_dir = e.file_type().await.map(|t| t.is_dir()).unwrap_or(false);
                    names.push(if is_dir { format!("{name}/") } else { name });
                }
                names.sort();
                Ok(cap(names.join("\n")))
            }
            "bash" => {
                let (code, text) = self.sh(&s("command")?).await?;
                Ok(format!("{text}\n[exit {code}]"))
            }
            other => bail!("unknown tool {other}"),
        }
    }

    /// Run a shell command in the workspace: (exit code, capped output).
    /// With a jail, it runs inside the sandbox (M6); a sandbox that cannot
    /// run it under `mode = "required"` is an error, and nothing runs.
    pub async fn sh(&self, cmd: &str) -> Result<(i32, String)> {
        let argv = vec![bash().to_string_lossy().into_owned(), "-lc".to_string(), cmd.to_string()];
        let (argv, env) = match &self.jail {
            Some(j) => {
                let w = j.sandbox.wrap(&j.profile, &argv)?;
                (w.argv, w.env)
            }
            None => (argv, None),
        };
        let mut command = backspace_runner::tokio_cmd(&argv[0]);
        command
            .args(&argv[1..])
            .current_dir(&self.root)
            .stdin(std::process::Stdio::null())
            .kill_on_drop(true);
        if let Some(env) = env {
            command.env_clear().envs(env);
        }
        let child = command.output();
        let out = tokio::time::timeout(self.bash_timeout, child)
            .await
            .map_err(|_| anyhow!("timed out after {}s", self.bash_timeout.as_secs()))??;
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        Ok((
            out.status.code().unwrap_or(-1),
            cap(text.trim_end().to_string()),
        ))
    }

    fn rel(&self, p: &Path) -> String {
        p.strip_prefix(&self.root)
            .unwrap_or(p)
            .display()
            .to_string()
    }
}

fn cap(mut s: String) -> String {
    if s.len() > MAX_OUTPUT {
        let keep = crate::router::truncate(&s, MAX_OUTPUT).len();
        s.truncate(keep);
        s.push_str("\n[output truncated]");
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ws() -> Workspace {
        Workspace {
            root: PathBuf::from("/tmp/ws"),
            bash_timeout: Duration::from_secs(5),
            jail: None,
        }
    }

    #[test]
    fn resolve_blocks_escape() {
        let w = ws();
        assert_eq!(
            w.resolve("a/../b.txt").unwrap(),
            PathBuf::from("/tmp/ws/b.txt")
        );
        assert_eq!(w.resolve("/tmp/ws/c").unwrap(), PathBuf::from("/tmp/ws/c"));
        assert!(w.resolve("../etc/passwd").is_err());
        assert!(w.resolve("/etc/passwd").is_err());
    }

    #[tokio::test]
    async fn write_edit_read_bash() {
        let dir = std::env::temp_dir().join(format!("bs-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let w = Workspace {
            root: dir.clone(),
            bash_timeout: Duration::from_secs(5),
            jail: None,
        };
        w.run(
            "write",
            &json!({"path": "x/a.txt", "content": "hello world"}),
        )
        .await
        .unwrap();
        w.run(
            "edit",
            &json!({"path": "x/a.txt", "old_text": "world", "new_text": "backspace"}),
        )
        .await
        .unwrap();
        assert_eq!(
            w.run("read", &json!({"path": "x/a.txt"})).await.unwrap(),
            "hello backspace"
        );
        let out = w
            .run("bash", &json!({"command": "cat x/a.txt"}))
            .await
            .unwrap();
        assert!(out.starts_with("hello backspace") && out.ends_with("[exit 0]"));
        let _ = std::fs::remove_dir_all(dir);
    }
}
