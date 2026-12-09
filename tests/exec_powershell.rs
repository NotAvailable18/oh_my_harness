//! Реальный запуск `exec`: на Windows это PowerShell (pwsh → powershell → cmd),
//! вывод приходит целиком, `shell:"cmd"` выбирает cmd.exe явно.
use harness::tools::execute;
use serde_json::json;

#[tokio::test]
async fn exec_runs_powershell_by_default() {
    let root = std::env::current_dir().unwrap();
    let out = execute(
        &root,
        "exec",
        &json!({ "command": "Write-Output 'moh-ps-ok'", "timeout_s": 60 }),
    )
    .await
    .unwrap();
    assert!(out.contains("moh-ps-ok"), "вывод: {out}");
}

#[cfg(windows)]
#[tokio::test]
async fn exec_can_pick_cmd() {
    let root = std::env::current_dir().unwrap();
    let out = execute(
        &root,
        "exec",
        &json!({ "command": "echo moh-cmd-ok", "shell": "cmd", "timeout_s": 60 }),
    )
    .await
    .unwrap();
    assert!(out.contains("moh-cmd-ok"), "вывод: {out}");
}

#[tokio::test]
async fn exec_reports_stderr_and_exit_code() {
    let root = std::env::current_dir().unwrap();
    let out = execute(
        &root,
        "exec",
        &json!({ "command": "Write-Error 'boom'; exit 3", "timeout_s": 60 }),
    )
    .await
    .unwrap();
    assert!(out.contains("[stderr]"), "вывод: {out}");
    assert!(out.contains("[exit code: 3]"), "вывод: {out}");
}
