use std::{fs, process::Command};

#[test]
fn separate_processes_see_the_same_configuration() {
    let dir = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("cli-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_herald"))
            .current_dir(&dir)
            .env("HERALD_DB", "state.sqlite")
            .env("HERALD_TOKENS", ".")
            .args(args)
            .output()
            .unwrap()
    };
    let set = run(&["config", "1", "2", "on"]);
    assert!(set.status.success());
    assert_eq!(set.stdout, run(&["config", "1", "2", "get"]).stdout);
    assert!(!run(&["config", "0", "2", "on"]).status.success());
    assert!(!run(&["config", "1", "2", "maybe"]).status.success());
    for id in [1, 2] {
        fs::write(dir.join(format!("{id}.token")), "invalid fixture").unwrap();
    }
    let failed = run(&["serve"]);
    assert!(!failed.status.success());
    let errors = String::from_utf8(failed.stderr).unwrap();
    assert!(errors.contains("Tenant 1 stopped") && errors.contains("Tenant 2 stopped"));
    assert!(!errors.contains("fixture"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn onboarding_cli_is_persistent_and_scoped() {
    let dir = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("onboard-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let run = |args: &[&str]| {
        let output = Command::new(env!("CARGO_BIN_EXE_herald"))
            .current_dir(&dir)
            .env("HERALD_DB", "state.sqlite")
            .arg("welcome")
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success());
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()
    };
    run(&["1", "2", "channel", "123"]);
    run(&["1", "2", "role", "45"]);
    run(&["1", "2", "message", "**Hello!**"]);
    let saved = run(&["1", "2", "get"]);
    assert_eq!(saved["message"], "**Hello!**");
    assert_eq!(saved["channel"], "123");
    assert_eq!(saved["role"], "45");
    assert!(run(&["1", "3", "get"])["channel"].is_null());
    assert!(run(&["3", "2", "get"])["role"].is_null());
    assert!(run(&["1", "2", "channel", "off"])["channel"].is_null());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn noncanonical_token_filename_is_reported_and_not_served() {
    let dir = std::env::current_dir()
        .unwrap()
        .join("target")
        .join(format!("token-names-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    // "01" parses as app 1 but is not the canonical "1.token" filename.
    fs::write(dir.join("01.token"), "invalid fixture").unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_herald"))
        .current_dir(&dir)
        .env("HERALD_DB", "state.sqlite")
        .env("HERALD_TOKENS", ".")
        .arg("serve")
        .output()
        .unwrap();

    assert!(!output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("Ignoring token file"));
    assert!(stderr.contains("01.token"));
    assert!(stderr.contains("canonical"));
    // The file contents are never read for a lexically invalid name.
    assert!(!stderr.contains("invalid fixture"));
    // No tenant task was spawned, so the empty-set guard fires instead.
    assert!(!stderr.contains("Tenant 1 stopped"));

    fs::remove_dir_all(dir).unwrap();
}
