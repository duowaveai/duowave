//! DuoWave's plugin for Claude Code (docs/plans/work-systems.md, stage 3, D6): http hooks that post a session's
//! events to this gateway — a prompt, a question of rights, a tool call before and after it runs (the event log and
//! the watch rules, docs/plans/course-and-lessons.md), the end of a turn, a failure, the session's end. The
//! person installs and removes it with the commands the panel shows; DuoWave never edits Claude Code's settings itself.
//! The plugin sits in a local marketplace (Claude Code installs a plugin from a marketplace only), in DuoWave's data
//! folder. The hooks carry this system's key; without DuoWave running they fail quietly (an http hook that cannot
//! reach its address is no decision), and Claude Code works as it always did. Since 1.2.0 the plugin brings the
//! Workshop's bench too (`.mcp.json`, docs/plans/widgets-apps.md, §10): Claude Code builds drafts there with its own
//! key, which may write and check drafts and never install.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Value};

use crate::talk::system::BenchLink;

/// The secret that a hook shows: this system's key for events in.
pub const KEY_SECRET: &str = "work-system:claude-code:hooks";
/// The bench's key the plugin carries (`agent.build`), and its id among the home's keys.
pub const BENCH_SECRET: &str = "work-system:claude-code:bench";
pub const BENCH_ID_SECRET: &str = "work-system:claude-code:bench-id";
/// The bench's name among Claude Code's MCP servers.
pub const BENCH_SERVER: &str = "duowave-bench";
/// The marketplace's and the plugin's names, as Claude Code's commands take them.
pub const MARKETPLACE: &str = "duowave-local";
pub const PLUGIN: &str = "duowave";
/// The hooks' address on this gateway.
pub const HOOKS_PATH: &str = "/api/v1/work-systems/claude-code/hooks";
/// The plugin's version: a new one for each change of its hooks, so that `claude plugin update` takes it. The hooks
/// carry it in a header (`VERSION_HEADER`), so the gateway hears which plugin a session has; 1.0.0 posted without it.
pub const PLUGIN_VERSION: &str = "1.2.0";
/// The header a hook names its plugin's version in.
pub const VERSION_HEADER: &str = "X-DuoWave-Plugin";
/// The version of a plugin whose hooks post without the header: the first.
pub const FIRST_VERSION: &str = "1.0.0";

/// Whether `heard` is an older version than `than` (`1.0.0` before `1.1.0`); a version that does not read is older.
pub fn older(heard: &str, than: &str) -> bool {
    let parts =
        |version: &str| -> Option<Vec<u64>> { version.trim().split('.').map(|part| part.parse().ok()).collect() };
    match (parts(heard), parts(than)) {
        (Some(heard), Some(than)) => heard < than,
        (None, Some(_)) => true,
        _ => false,
    }
}

/// The plugin as written, and the commands for a terminal that install and remove it.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginView {
    pub dir: String,
    pub install: Vec<String>,
    pub remove: Vec<String>,
    /// The commands that bring an installed plugin to this version: the marketplace read again, then the plugin.
    pub update: Vec<String>,
    /// Claude Code already knows a marketplace `duowave-local` in another folder — another DuoWave's, a test
    /// gateway's: where. Its plugin sends to an address that may be gone, and ours will not install over it until the
    /// person removes it (the live check of 05.12).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elsewhere: Option<String>,
}

/// One hook: a POST of the event to this gateway with the key.
fn hook(url: &str, key: &str, timeout: u64) -> Value {
    json!([{ "hooks": [{
        "type": "http",
        "url": url,
        "headers": { "Authorization": format!("Bearer {key}"), VERSION_HEADER: PLUGIN_VERSION },
        "timeout": timeout,
    }]}])
}

/// The plugin's files under `dir`: the marketplace, the plugin's manifest, its hooks, and with a bench its MCP server
/// (`.mcp.json`). Written again each time (a new key or port goes in); the commands to install and remove it.
pub fn write(dir: &Path, port: u16, key: &str, bench: Option<&BenchLink>) -> std::io::Result<PluginView> {
    let url = format!("http://127.0.0.1:{port}{HOOKS_PATH}");
    let plugin = dir.join(PLUGIN);
    std::fs::create_dir_all(dir.join(".claude-plugin"))?;
    std::fs::create_dir_all(plugin.join(".claude-plugin"))?;
    std::fs::create_dir_all(plugin.join("hooks"))?;
    let marketplace = json!({
        "name": MARKETPLACE,
        "owner": { "name": "DuoWave" },
        "plugins": [{
            "name": PLUGIN,
            "source": format!("./{PLUGIN}"),
            "description": "Tells DuoWave what your Claude Code sessions do, so you can ask by voice how they go.",
        }],
    });
    let manifest = json!({
        "name": PLUGIN,
        "version": PLUGIN_VERSION,
        "description": "DuoWave hears your Claude Code sessions: a prompt, a question of rights, the end of a turn.",
    });
    // A question of rights waits for the person's answer (works/plugs/claude.rs, ASK_WAIT) a little less than this.
    let ask = super::claude::ASK_WAIT.as_secs() + 30;
    let hooks = json!({ "hooks": {
        "SessionStart": hook(&url, key, 5),
        "UserPromptSubmit": hook(&url, key, 5),
        "PermissionRequest": hook(&url, key, ask),
        "PreToolUse": hook(&url, key, 5),
        "PostToolUse": hook(&url, key, 5),
        "PostToolUseFailure": hook(&url, key, 5),
        "Stop": hook(&url, key, 10),
        "StopFailure": hook(&url, key, 5),
        "SessionEnd": hook(&url, key, 5),
    }});
    let pretty = |value: &Value| serde_json::to_string_pretty(value).unwrap_or_default() + "\n";
    std::fs::write(dir.join(".claude-plugin/marketplace.json"), pretty(&marketplace))?;
    std::fs::write(plugin.join(".claude-plugin/plugin.json"), pretty(&manifest))?;
    std::fs::write(plugin.join("hooks/hooks.json"), pretty(&hooks))?;
    let servers = plugin.join(".mcp.json");
    match bench {
        Some(bench) => {
            let mcp = json!({ "mcpServers": { BENCH_SERVER: {
                "type": "http",
                "url": bench.url,
                "headers": { "Authorization": format!("Bearer {}", bench.bearer) },
            }}});
            std::fs::write(&servers, pretty(&mcp))?;
        }
        None => {
            let _ = std::fs::remove_file(&servers);
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // The keys are in them: the person's own.
        for file in [plugin.join("hooks/hooks.json"), servers] {
            if file.exists() {
                let _ = std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600));
            }
        }
    }
    let shown = dir.display().to_string();
    let quoted = crate::works::harness::claude_code::quoted(&shown);
    Ok(PluginView {
        dir: shown,
        install: vec![
            format!("claude plugin marketplace add {quoted}"),
            format!("claude plugin install {PLUGIN}@{MARKETPLACE}"),
        ],
        remove: vec![
            format!("claude plugin uninstall {PLUGIN}@{MARKETPLACE}"),
            format!("claude plugin marketplace remove {MARKETPLACE}"),
        ],
        update: vec![
            format!("claude plugin marketplace update {MARKETPLACE}"),
            format!("claude plugin update {PLUGIN}@{MARKETPLACE}"),
        ],
        elsewhere: None,
    })
}

/// Where Claude Code's marketplace `duowave-local` points, when it is not `ours`: read from its own list of
/// marketplaces under `home`, never changed. None — not added, or ours.
pub fn other_marketplace(home: &Path, ours: &Path) -> Option<String> {
    let text = std::fs::read_to_string(home.join(".claude/plugins/known_marketplaces.json")).ok()?;
    let known: Value = serde_json::from_str(&text).ok()?;
    let path = known.get(MARKETPLACE)?.get("source")?.get("path")?.as_str()?;
    let same = |a: &Path, b: &Path| {
        let canonical = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        canonical(a) == canonical(b)
    };
    (!same(Path::new(path), ours)).then(|| path.to_string())
}

/// Where the plugin lives: beside the works' folder, in DuoWave's data.
pub fn dir_of(works_dir: &Path) -> PathBuf {
    works_dir.with_file_name("claude-plugin")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plugin_posts_its_events_here_with_the_key_and_says_how_to_install_it() {
        let dir = tempfile::tempdir().unwrap();
        let bench = BenchLink { url: "http://127.0.0.1:7780/mcp/workshop".into(), bearer: "vgw_bench".into() };
        let view = write(dir.path(), 7780, "k-123", Some(&bench)).unwrap();
        let read = |path: &str| -> Value {
            serde_json::from_str(&std::fs::read_to_string(dir.path().join(path)).unwrap()).unwrap()
        };
        let marketplace = read(".claude-plugin/marketplace.json");
        assert_eq!(marketplace["name"], MARKETPLACE);
        assert_eq!(marketplace["plugins"][0]["source"], "./duowave");
        assert_eq!(read("duowave/.claude-plugin/plugin.json")["name"], PLUGIN);
        assert_eq!(read("duowave/.claude-plugin/plugin.json")["version"], "1.2.0");
        let hooks = read("duowave/hooks/hooks.json");
        let stop = &hooks["hooks"]["Stop"][0]["hooks"][0];
        assert_eq!(stop["type"], "http");
        assert_eq!(stop["url"], "http://127.0.0.1:7780/api/v1/work-systems/claude-code/hooks");
        assert_eq!(stop["headers"]["X-DuoWave-Plugin"], "1.2.0");
        assert_eq!(stop["headers"]["Authorization"], "Bearer k-123");
        assert!(hooks["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"].as_u64().unwrap() > 120);
        for event in ["PreToolUse", "PostToolUse", "PostToolUseFailure"] {
            assert_eq!(hooks["hooks"][event][0]["hooks"][0]["url"], stop["url"], "{event}");
            assert_eq!(hooks["hooks"][event][0]["hooks"][0]["timeout"], 5, "{event}");
        }
        // The Workshop's bench, with its own key, readable by the person only.
        let mcp = read("duowave/.mcp.json");
        let server = &mcp["mcpServers"]["duowave-bench"];
        assert_eq!((server["type"].as_str(), server["url"].as_str()), (Some("http"), Some(bench.url.as_str())));
        assert_eq!(server["headers"]["Authorization"], "Bearer vgw_bench");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |path: &str| std::fs::metadata(dir.path().join(path)).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode("duowave/.mcp.json"), 0o600);
            assert_eq!(mode("duowave/hooks/hooks.json"), 0o600);
        }
        write(dir.path(), 7780, "k-123", None).unwrap();
        assert!(!dir.path().join("duowave/.mcp.json").exists(), "no bench, no server");
        assert_eq!(view.install[1], "claude plugin install duowave@duowave-local");
        assert!(view.install[0].starts_with("claude plugin marketplace add "));
        assert_eq!(view.remove.len(), 2);
        assert_eq!(
            view.update,
            vec!["claude plugin marketplace update duowave-local", "claude plugin update duowave@duowave-local"]
        );
    }

    /// The live check of 05.12: Claude Code still knew `duowave-local` of a test gateway that was gone.
    #[test]
    fn another_duowave_local_marketplace_is_told() {
        let home = tempfile::tempdir().unwrap();
        let ours = home.path().join("data/claude-plugin");
        std::fs::create_dir_all(&ours).unwrap();
        assert_eq!(other_marketplace(home.path(), &ours), None, "Claude Code knows none");
        let list = home.path().join(".claude/plugins/known_marketplaces.json");
        std::fs::create_dir_all(list.parent().unwrap()).unwrap();
        let known =
            |path: &str| json!({ MARKETPLACE: { "source": { "source": "directory", "path": path } } }).to_string();
        std::fs::write(&list, known("/gone/test/claude-plugin")).unwrap();
        assert_eq!(other_marketplace(home.path(), &ours).as_deref(), Some("/gone/test/claude-plugin"));
        std::fs::write(&list, known(&ours.display().to_string())).unwrap();
        assert_eq!(other_marketplace(home.path(), &ours), None, "ours");
    }

    #[test]
    fn an_older_version_is_older() {
        assert!(older(FIRST_VERSION, PLUGIN_VERSION));
        assert!(older("1.0.9", "1.1.0") && older("0.9", "1.0.0") && older("x", "1.1.0"));
        assert!(!older("1.1.0", "1.1.0") && !older("1.2.0", "1.1.0") && !older("1.10.0", "1.9.0"));
    }
}
