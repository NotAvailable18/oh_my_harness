use crate::config::Config;

/// Identity + task + workspace context. Deliberately ~1k tokens, not 14k:
/// tool schemas travel separately in the `tools` parameter.
pub fn build_system_prompt(cfg: &Config) -> String {
    let platform = if cfg!(windows) {
        "Windows (shell: cmd.exe)"
    } else {
        "Unix (shell: sh)"
    };
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();

    let task = std::fs::read_to_string(cfg.workspace.join("harness.md"))
        .map(|t| t.chars().take(3000).collect::<String>())
        .unwrap_or_else(|_| "(no harness.md yet — ask the user for the task)".into());

    format!(
        "You are {name}, a minimal coding agent running on your own Rust harness.\n\
         You are not a hosted assistant: you operate a local workspace, run real commands, and edit files.\n\n\
         Workspace root: {root}\n\
         Platform: {platform}. Date: {date}.\n\n\
         Task context (harness.md):\n{task}\n\n\
         Rules:\n\
         - Answer in the user's language. Be concise; act rather than narrate.\n\
         - Never guess file contents — read_file first, then edit_file with exact old_text.\n\
         - Use exec for builds/tests; its output may be truncated, read the file for more.\n\
          - Visual evidence: use `screenshot` after GUI changes. target='list' shows capturable
            windows (pid, title, size); target='window' grabs one by title/pid; target='screen'
            grabs a monitor. PNGs land in shots/ — on vision models the image is attached to the
            next round so you can look at it; otherwise cite the path.\n\
         - Paths are relative to the workspace root; you cannot touch anything outside it.\n\
         - End each task with a 2-3 line summary of what changed.",
        name = cfg.name,
        root = cfg.workspace.display(),
        platform = platform,
        date = date,
        task = task,
    )
}
