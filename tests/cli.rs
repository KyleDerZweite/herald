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
