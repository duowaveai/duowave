//! A device that stepped down as the hub (docs/plans/self-host.md, 2.3): its start sweeps nothing of the home away.

use super::helpers_builtin::computer_with;
use crate::home::hub_install::{Moved, HUB_MOVED};

/// A gateway with a state folder of its own, a work's folder no work of its database bears, and maybe `hub_moved`:
/// whether the folder is still there after the next start.
fn kept_after_a_start(stepped_down: bool) -> bool {
    let state = tempfile::tempdir().unwrap();
    let vars = [("STATE_DIR", state.path().to_str().unwrap())];
    let (app, data) = computer_with(&vars, |_| {});
    if stepped_down {
        let moved: Moved = serde_json::from_value(serde_json::json!({
            "home": "home-1", "epoch": 1, "to": "gateway-new", "to_name": "Мак", "at": "2026-12-15T17:09:18Z",
        }))
        .unwrap();
        app.settings.set(&HUB_MOVED, &moved, None).unwrap();
    }
    let work = data.path().join("files/work/w0123456789ab");
    std::fs::create_dir_all(&work).unwrap();
    std::fs::write(work.join("chart.png"), b"png").unwrap();
    drop(app);
    let config = crate::config::Config::for_tests(&crate::config::Env::from_pairs([
        ("STATE_DIR", state.path().to_str().unwrap()),
        ("DATA_DIR", data.path().to_str().unwrap()),
        ("PLUGINS_BUNDLED", "false"),
    ]));
    let again = crate::app::App::build(config).unwrap();
    drop(again);
    work.join("chart.png").is_file()
}

/// A hub's start sweeps the works' folders its database no longer keeps; a device that stepped down as the hub keeps
/// no works and sweeps none: the hand check of 15.12 lost the works' files of the home it had just given away so.
#[tokio::test]
async fn a_device_that_stepped_down_as_the_hub_sweeps_no_works_folders() {
    assert!(!kept_after_a_start(false), "a hub sweeps a folder no work bears");
    assert!(kept_after_a_start(true), "a device that stepped down sweeps none");
}
