use serde::{Deserialize, Serialize};
use std::{
    io::Write,
    process::{Command, Stdio},
};
#[derive(Serialize, Deserialize)]
pub struct Login {
    pub address: String,
    pub key: String,
}
fn tool(action: &str) -> Command {
    let mut cmd = Command::new("secret-tool");
    cmd.arg(action).stderr(Stdio::null());
    if action == "store" {
        cmd.arg("--label=Immich Swipe");
    }
    cmd.args(["application", "io.github.itshalti.ImmichSwipe"]);
    cmd
}
pub fn load() -> Option<Login> {
    let result = tool("lookup").output().ok()?;
    if !result.status.success() {
        return None;
    }
    serde_json::from_slice(&result.stdout).ok()
}
pub fn save(login: &Login) -> Option<()> {
    let mut child = tool("store")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .ok()?;
    let bytes = serde_json::to_vec(login).ok()?;
    let written = child.stdin.take()?.write_all(&bytes);
    let status = child.wait().ok()?;
    (written.is_ok() && status.success()).then_some(())
}
