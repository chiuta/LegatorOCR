//! `--check-update` from the command line. No test touches the network: the sealed mode refuses
//! before anything starts, and the rest runs against a stand-in `curl`.

use std::process::Command;

fn exe() -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_legatorocr"));
    c.env_remove("LEGATOROCR_OFFLINE");
    c
}

#[test]
fn sealed_mode_refuses_the_update_check_without_contacting_anyone() {
    for mut c in [
        {
            let mut c = exe();
            c.args(["--offline", "--check-update"]);
            c
        },
        {
            let mut c = exe();
            c.arg("--check-update").env("LEGATOROCR_OFFLINE", "1");
            c
        },
    ] {
        let out = c.output().unwrap();
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(!out.status.success());
        assert!(err.contains("sealed mode"), "{err}");
        assert!(!err.contains("contacting"), "{err}");
    }
}

#[cfg(unix)]
#[test]
fn a_newer_release_is_reported_with_the_releases_page() {
    use std::os::unix::fs::PermissionsExt;
    let dir = std::env::temp_dir().join(format!("lgr-check-update-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let curl = dir.join("curl");
    std::fs::write(
        &curl,
        "#!/bin/sh\nprintf '%s\\n%s' '[{\"tag_name\":\"v999.0.0\",\"draft\":false}]' 200\n",
    )
    .unwrap();
    std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
    let out = exe()
        .arg("--check-update")
        .env("PATH", &dir)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let (text, err) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(out.status.success(), "{err}");
    assert!(
        err.contains("api.github.com") && err.contains("IP address"),
        "{err}"
    );
    assert!(
        text.contains(
            "version 999.0.0 is available: https://github.com/chiuta/LegatorOCR/releases"
        ),
        "{text}"
    );
}
