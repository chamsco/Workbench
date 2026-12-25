//! What depends on the operating system: the sandbox, the herdr adapter and the workspace
//! boundary. CI runs this one binary on macOS and Windows too.

mod herdr;
mod sandbox;
mod workspace_boundary;
