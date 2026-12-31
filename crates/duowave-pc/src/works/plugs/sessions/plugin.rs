//! DuoWave's plugins for the programs whose sessions a person begins by hand (docs/plans/agent-sessions.md, stages 1
//! and 3; docs/plans/work-systems.md, D6). A plugin posts a session's events to this gateway: a prompt, a question of
//! rights, a step before and after it runs, the end of a turn, a failure, the session's end. The person installs and
//! removes it with the commands the panel shows; DuoWave never edits a program's settings itself. The plugin sits in a
//! local marketplace, in DuoWave's data folder. Its hooks carry this system's key in files only the person reads;
//! without DuoWave running they fail quietly, and the program works as it always did.
//!
//! Claude Code's (1.3.0): http hooks, and one that waits in the session after its turn for the person's words
//! (`wait.sh`): they wake it. 1.2.0 brought the Workshop's bench (`.mcp.json`, docs/plans/widgets-apps.md, §10):
//! Claude Code builds drafts there with its own key, which may write and check drafts and never install.
//!
//! Codex's (1.0.0), by its documentation, not tried on a live program yet: its hooks are commands only, and each new
//! or changed one is trusted by the person inside Codex.

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{json, Value};

use super::CLAUDE_BY_HAND;
use crate::talk::system::BenchLink;
use crate::works::harness::claude_code::quoted;

/// The secret that a system's hooks show: its key for events in.
pub fn key_secret(system: &str) -> String {
    format!("work-system:{system}:hooks")
}
/// The bench's key the plugin carries (`agent.build`), and its id among the home's keys.
pub const BENCH_SECRET: &str = "work-system:claude-code:bench";
pub const BENCH_ID_SECRET: &str = "work-system:claude-code:bench-id";
/// The bench's name among Claude Code's MCP servers.
pub const BENCH_SERVER: &str = "duowave-bench";
/// The marketplace's and the plugin's names, as the programs' commands take them.
pub const MARKETPLACE: &str = "duowave-local";
pub const PLUGIN: &str = "duowave";
/// The version of Claude Code's plugin: a new one for each change of its hooks, so that `claude plugin update` takes
/// it. The hooks carry it in a header (`VERSION_HEADER`), so the gateway hears which plugin a session has; 1.0.0
/// posted without it.
pub const PLUGIN_VERSION: &str = "1.3.0";
/// The version of Codex's plugin.
pub const CODEX_VERSION: &str = "1.0.0";
/// The header a hook names its plugin's version in.
pub const VERSION_HEADER: &str = "X-DuoWave-Plugin";
/// The version of a plugin whose hooks post without the header: the first.
pub const FIRST_VERSION: &str = "1.0.0";
/// How long the hook that waits in a session may live: a day, then the next turn's end begins another.
const WAITS_FOR: u64 = 24 * 60 * 60;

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

/// What a plugin is written with.
pub struct PluginTo<'a> {
    /// Its folder: the marketplace's.
    pub dir: &'a Path,
    pub port: u16,
    /// The system's id: its address on this gateway.
    pub system: &'a str,
    pub key: &'a str,
    /// The Workshop's bench with its key: not for the plugin's removal.
    pub bench: Option<&'a BenchLink>,
    /// The program's own version, when it said one.
    pub version: Option<&'a str>,
    /// The events only a later version of the program knows (`SessionsCard::since`).
    pub since: &'a std::collections::BTreeMap<String, String>,
}

impl PluginTo<'_> {
    fn url(&self, what: &str) -> String {
        format!("http://127.0.0.1:{}/api/v1/work-systems/{}/{what}", self.port, self.system)
    }

    /// Whether the program knows the event: a settings file with an unknown one may be refused whole.
    fn knows(&self, event: &str) -> bool {
        match self.since.get(event) {
            Some(since) => self.version.is_some_and(|version| !older(version, since)),
            None => true,
        }
    }

    /// The address and the key for `curl -K`: never in a command line, where any program of the computer reads them.
    fn conf(&self, what: &str, plugin: &str) -> String {
        format!(
            "url = \"{}\"\nrequest = \"POST\"\nnoproxy = \"127.0.0.1\"\nheader = \"Content-Type: application/json\"\nheader = \"Authorization: Bearer {}\"\nheader = \"{VERSION_HEADER}: {plugin}\"\n",
            self.url(what),
            self.key,
        )
    }
}

/// The plugin as written, and the commands for a terminal that install and remove it.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PluginView {
    pub dir: String,
    pub install: Vec<String>,
    pub remove: Vec<String>,
    /// The commands that bring an installed plugin to this version: the marketplace read again, then the plugin.
    pub update: Vec<String>,
    /// What the person does inside the program after the commands: its own words for it (Codex: `/plugins`, `/hooks`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inside: Vec<String>,
    /// The program already knows a marketplace `duowave-local` in another folder — another DuoWave's, a test
    /// gateway's: where. Its plugin sends to an address that may be gone, and ours will not install over it until the
    /// person removes it (the live check of 05.12).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elsewhere: Option<String>,
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default() + "\n"
}

/// A file with a key in it: the person's own.
fn put_secret(file: &Path, text: &str) -> std::io::Result<()> {
    std::fs::write(file, text)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

/// Claude Code's plugin under `to.dir`: the marketplace, the plugin's manifest, its hooks, and with a bench its MCP
/// server (`.mcp.json`). Written again each time (a new key or port goes in); the commands to install and remove it.
pub fn claude(to: &PluginTo) -> std::io::Result<PluginView> {
    let plugin = to.dir.join(PLUGIN);
    let hooks_dir = plugin.join("hooks");
    std::fs::create_dir_all(to.dir.join(".claude-plugin"))?;
    std::fs::create_dir_all(plugin.join(".claude-plugin"))?;
    std::fs::create_dir_all(&hooks_dir)?;
    let marketplace = json!({
        "name": MARKETPLACE,
        "owner": { "name": "DuoWave" },
        "plugins": [{
            "name": PLUGIN,
            "source": format!("./{PLUGIN}"),
            "description": "Tells DuoWave what your Claude Code sessions do, so you can ask by voice how they go, answer them and go on with them.",
        }],
    });
    let manifest = json!({
        "name": PLUGIN,
        "version": PLUGIN_VERSION,
        "description": "DuoWave hears your Claude Code sessions: a prompt, a question, the end of a turn. Your words sent through DuoWave reach them.",
    });
    let url = to.url("hooks");
    let post = |timeout: u64| {
        json!({
            "type": "http",
            "url": url,
            "headers": { "Authorization": format!("Bearer {}", to.key), VERSION_HEADER: PLUGIN_VERSION },
            "timeout": timeout,
        })
    };
    // The session's start takes a command only, so its event goes by one.
    let run = |script: &str, more: Value| {
        let mut hook = match cfg!(windows) {
            true => json!({
                "type": "command",
                "shell": "powershell",
                "command": format!("& \"${{CLAUDE_PLUGIN_ROOT}}/hooks/{script}.ps1\""),
            }),
            false => json!({
                "type": "command",
                // In place of the shell that runs it: the hook's parent is the program, and the hook ends with it.
                "command": format!("exec sh \"${{CLAUDE_PLUGIN_ROOT}}/hooks/{script}.sh\""),
            }),
        };
        if let (Some(hook), Value::Object(more)) = (hook.as_object_mut(), more) {
            hook.extend(more);
        }
        hook
    };
    let waits = || run("wait", json!({ "asyncRewake": true, "timeout": WAITS_FOR }));
    // A question waits for the person's answer (sessions/mod.rs, ASK_WAIT) a little less than this.
    let ask = super::ASK_WAIT.as_secs() + 30;
    let mut hooks = serde_json::Map::new();
    let mut on = |event: &str, list: Vec<Value>| {
        if to.knows(event) {
            hooks.insert(event.to_string(), json!([{ "hooks": list }]));
        }
    };
    on("SessionStart", vec![run("hook", json!({ "timeout": 10 })), waits()]);
    on("UserPromptSubmit", vec![post(5)]);
    on("PermissionRequest", vec![post(ask)]);
    on("PreToolUse", vec![post(5)]);
    on("PostToolUse", vec![post(5)]);
    on("PostToolUseFailure", vec![post(5)]);
    on("Stop", vec![post(10), waits()]);
    on("StopFailure", vec![post(5)]);
    on("Interrupt", vec![post(5)]);
    on("SessionEnd", vec![post(5)]);
    std::fs::write(to.dir.join(".claude-plugin/marketplace.json"), pretty(&marketplace))?;
    std::fs::write(plugin.join(".claude-plugin/plugin.json"), pretty(&manifest))?;
    put_secret(&hooks_dir.join("hooks.json"), &pretty(&json!({ "hooks": hooks })))?;
    put_secret(&hooks_dir.join("hook.conf"), &to.conf("hooks", PLUGIN_VERSION))?;
    put_secret(&hooks_dir.join("wait.conf"), &to.conf("wait", PLUGIN_VERSION))?;
    for (name, text) in [
        ("hook.sh", include_str!("hook.sh")),
        ("wait.sh", include_str!("wait.sh")),
        ("hook.ps1", include_str!("hook.ps1")),
        ("wait.ps1", include_str!("wait.ps1")),
    ] {
        std::fs::write(hooks_dir.join(name), text)?;
    }
    let servers = plugin.join(".mcp.json");
    match to.bench {
        Some(bench) => {
            let mcp = json!({ "mcpServers": { BENCH_SERVER: {
                "type": "http",
                "url": bench.url,
                "headers": { "Authorization": format!("Bearer {}", bench.bearer) },
            }}});
            put_secret(&servers, &pretty(&mcp))?;
        }
        None => {
            let _ = std::fs::remove_file(&servers);
        }
    }
    let lines = |action: &str| -> Vec<String> {
        let commands = claude_commands(action, &to.dir.display().to_string()).unwrap_or_default();
        commands
            .iter()
            .map(|args| format!("claude {}", args.iter().map(|arg| quoted(arg)).collect::<Vec<_>>().join(" ")))
            .collect()
    };
    Ok(PluginView {
        dir: to.dir.display().to_string(),
        install: lines("install"),
        remove: lines("remove"),
        update: lines("update"),
        ..PluginView::default()
    })
}

/// The arguments of Claude Code's commands that install, update or remove the plugin, or move it here from another
/// DuoWave (`move`: that one's goes, this one's comes).
pub fn claude_commands(action: &str, dir: &str) -> Option<Vec<Vec<String>>> {
    let plugin = format!("{PLUGIN}@{MARKETPLACE}");
    let words = |args: &[&str]| args.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();
    Some(match action {
        "install" => {
            vec![words(&["plugin", "marketplace", "add", dir]), words(&["plugin", "install", &plugin])]
        }
        "remove" => {
            vec![words(&["plugin", "uninstall", &plugin]), words(&["plugin", "marketplace", "remove", MARKETPLACE])]
        }
        "move" => [claude_commands("remove", dir)?, claude_commands("install", dir)?].concat(),
        // The plugin's files were just written again: the marketplace reads them, the plugin takes the new version;
        // sessions begun after it have the new hooks.
        "update" => {
            vec![words(&["plugin", "marketplace", "update", MARKETPLACE]), words(&["plugin", "update", &plugin])]
        }
        _ => return None,
    })
}

/// Codex's plugin under `to.dir` (learn.chatgpt.com/docs, read 26.12.2026): a marketplace of its own shape, and hooks
/// that are commands. It is installed and trusted inside Codex: no command of a terminal does either.
pub fn codex(to: &PluginTo) -> std::io::Result<PluginView> {
    let plugin = to.dir.join(PLUGIN);
    let hooks_dir = plugin.join("hooks");
    let market_dir = to.dir.join(".agents/plugins");
    std::fs::create_dir_all(&market_dir)?;
    std::fs::create_dir_all(&hooks_dir)?;
    let marketplace = json!({
        "name": MARKETPLACE,
        "interface": { "displayName": "DuoWave" },
        "plugins": [{
            "name": PLUGIN,
            "source": { "source": "local", "path": format!("./{PLUGIN}") },
            "policy": { "installation": "AVAILABLE", "authentication": "ON_INSTALL" },
            "category": "Productivity",
        }],
    });
    let manifest = json!({
        "name": PLUGIN,
        "version": CODEX_VERSION,
        "description": "DuoWave hears your Codex sessions: a prompt, a question, the end of a turn. Your words sent through DuoWave reach them.",
        "hooks": "./hooks/hooks.json",
    });
    let run = |seconds: u64| {
        json!([{ "hooks": [{
            "type": "command",
            "command": format!("sh \"$PLUGIN_ROOT/hooks/hook.sh\" {seconds}"),
            "commandWindows": format!(
                "powershell -NoProfile -ExecutionPolicy Bypass -File \"%PLUGIN_ROOT%\\hooks\\hook.ps1\" {seconds}"
            ),
            "timeout": seconds + 5,
        }]}])
    };
    let mut hooks = serde_json::Map::new();
    let ask = super::ASK_WAIT.as_secs() + 20;
    // Its last two are given three seconds by Codex itself.
    for (event, seconds) in [
        ("SessionStart", 5),
        ("UserPromptSubmit", 5),
        ("PermissionRequest", ask),
        ("PreToolUse", 5),
        ("PostToolUse", 5),
        ("Stop", 10),
        ("Interrupt", 2),
        ("SessionEnd", 2),
    ] {
        if to.knows(event) {
            hooks.insert(event.to_string(), run(seconds));
        }
    }
    std::fs::write(market_dir.join("marketplace.json"), pretty(&marketplace))?;
    std::fs::write(plugin.join("plugin.json"), pretty(&manifest))?;
    std::fs::write(hooks_dir.join("hooks.json"), pretty(&json!({ "hooks": hooks })))?;
    put_secret(&hooks_dir.join("hook.conf"), &to.conf("hooks", CODEX_VERSION))?;
    std::fs::write(hooks_dir.join("hook.sh"), include_str!("hook.sh"))?;
    std::fs::write(hooks_dir.join("hook.ps1"), include_str!("hook.ps1"))?;
    let shown = to.dir.display().to_string();
    Ok(PluginView {
        install: vec![format!("codex plugin marketplace add {}", quoted(&shown))],
        remove: vec![format!("codex plugin marketplace remove {MARKETPLACE}")],
        update: vec![format!("codex plugin marketplace upgrade {MARKETPLACE}")],
        inside: vec!["/plugins".into(), "/hooks".into()],
        dir: shown,
        elsewhere: None,
    })
}

/// Whose plugin of DuoWave a program has, by the program's own records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plugged {
    /// This DuoWave's.
    Here,
    /// Another DuoWave's on this computer, from this folder: its sessions tell that one, never us.
    Elsewhere(String),
    Nobody,
    /// The program keeps no records we can read.
    Untold,
}

/// Whose plugin Claude Code has, read from its own records under `home`, never changed: where its marketplace
/// `duowave-local` points, and whether the plugin was installed from it. `ours` is this DuoWave's folder of the plugin.
pub fn claude_plugged(home: &Path, ours: &Path) -> Plugged {
    let read = |name: &str| -> Option<Value> {
        let text = std::fs::read_to_string(home.join(".claude/plugins").join(name)).ok()?;
        serde_json::from_str(&text).ok()
    };
    let known = read("known_marketplaces.json");
    let path = known.as_ref().and_then(|known| known.pointer(&format!("/{MARKETPLACE}/source/path"))?.as_str());
    let Some(path) = path else { return Plugged::Nobody };
    let same = |a: &Path, b: &Path| {
        let canonical = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        canonical(a) == canonical(b)
    };
    if !same(Path::new(path), ours) {
        return Plugged::Elsewhere(path.to_string());
    }
    // The marketplace alone hears nothing. A list of the installed we cannot read says nothing against it.
    let installed = read("installed_plugins.json").and_then(|list| list.get("plugins").cloned());
    match installed.is_none_or(|list| list.get(format!("{PLUGIN}@{MARKETPLACE}")).is_some()) {
        true => Plugged::Here,
        false => Plugged::Nobody,
    }
}

/// Where a system's plugin lives: beside the works' folder, in DuoWave's data.
pub fn dir_of(works_dir: &Path, system: &str) -> PathBuf {
    match system {
        CLAUDE_BY_HAND => works_dir.with_file_name("claude-plugin"),
        system => works_dir.with_file_name(format!("plugin-{system}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plugin_posts_its_events_here_with_the_key_and_says_how_to_install_it() {
        let dir = tempfile::tempdir().unwrap();
        let bench = BenchLink { url: "http://127.0.0.1:7780/mcp/workshop".into(), bearer: "vgw_bench".into() };
        let since = super::super::card::SessionsCard::claude_code().since;
        let to = |bench, version| PluginTo {
            dir: dir.path(),
            port: 7780,
            system: CLAUDE_BY_HAND,
            key: "k-123",
            bench,
            version,
            since: &since,
        };
        let view = claude(&to(Some(&bench), Some("2.1.337"))).unwrap();
        let read = |path: &str| -> Value {
            serde_json::from_str(&std::fs::read_to_string(dir.path().join(path)).unwrap()).unwrap()
        };
        let marketplace = read(".claude-plugin/marketplace.json");
        assert_eq!(marketplace["name"], MARKETPLACE);
        assert_eq!(marketplace["plugins"][0]["source"], "./duowave");
        assert_eq!(read("duowave/.claude-plugin/plugin.json")["name"], PLUGIN);
        assert_eq!(read("duowave/.claude-plugin/plugin.json")["version"], PLUGIN_VERSION);
        let hooks = read("duowave/hooks/hooks.json");
        let stop = &hooks["hooks"]["Stop"][0]["hooks"][0];
        assert_eq!(stop["type"], "http");
        assert_eq!(stop["url"], "http://127.0.0.1:7780/api/v1/work-systems/claude-code/hooks");
        assert_eq!(stop["headers"]["X-DuoWave-Plugin"], PLUGIN_VERSION);
        assert_eq!(stop["headers"]["Authorization"], "Bearer k-123");
        assert!(hooks["hooks"]["PermissionRequest"][0]["hooks"][0]["timeout"].as_u64().unwrap() >= 600);
        // The session's start takes no http hook; the hook that waits stands there and at the turn's end.
        let start = &hooks["hooks"]["SessionStart"][0]["hooks"];
        assert!(start.as_array().unwrap().iter().all(|hook| hook["type"] == "command"), "{start}");
        for waits in [&start[1], &hooks["hooks"]["Stop"][0]["hooks"][1]] {
            assert_eq!((&waits["asyncRewake"], &waits["timeout"]), (&json!(true), &json!(86_400)));
            assert!(!waits["command"].as_str().unwrap().contains("k-123"), "the key is in a file, not in a command");
        }
        assert!(hooks["hooks"].get("Interrupt").is_some());
        let conf = std::fs::read_to_string(dir.path().join("duowave/hooks/wait.conf")).unwrap();
        assert!(conf.contains("/api/v1/work-systems/claude-code/wait") && conf.contains("Bearer k-123"), "{conf}");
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
            for file in ["hooks.json", "hook.conf", "wait.conf"] {
                assert_eq!(mode(&format!("duowave/hooks/{file}")), 0o600, "{file}");
            }
        }
        claude(&to(None, Some("2.1.300"))).unwrap();
        assert!(!dir.path().join("duowave/.mcp.json").exists(), "no bench, no server");
        let hooks = read("duowave/hooks/hooks.json");
        assert!(hooks["hooks"].get("Interrupt").is_none(), "an older program does not know the event");
        assert_eq!(view.install[1], "claude plugin install duowave@duowave-local");
        assert!(view.install[0].starts_with("claude plugin marketplace add "));
        assert_eq!(view.remove.len(), 2);
        assert_eq!(
            view.update,
            vec!["claude plugin marketplace update duowave-local", "claude plugin update duowave@duowave-local"]
        );
    }

    /// Codex takes commands only, and the key stands in no file its settings show.
    #[test]
    fn codexs_plugin_runs_commands_and_is_trusted_inside() {
        let dir = tempfile::tempdir().unwrap();
        let to = PluginTo {
            dir: dir.path(),
            port: 7780,
            system: "p-084018193fe5",
            key: "k-9",
            bench: None,
            version: None,
            since: &Default::default(),
        };
        let view = codex(&to).unwrap();
        let read = |path: &str| std::fs::read_to_string(dir.path().join(path)).unwrap();
        let hooks: Value = serde_json::from_str(&read("duowave/hooks/hooks.json")).unwrap();
        for (event, list) in hooks["hooks"].as_object().unwrap() {
            assert_eq!(list[0]["hooks"][0]["type"], "command", "{event}");
        }
        assert!(!read("duowave/hooks/hooks.json").contains("k-9"));
        assert!(read("duowave/hooks/hook.conf").contains("/work-systems/p-084018193fe5/hooks"));
        assert_eq!(view.inside, ["/plugins", "/hooks"]);
        assert!(view.install[0].starts_with("codex plugin marketplace add "));
    }

    /// The live check of 05.12: Claude Code still knew `duowave-local` of a test gateway that was gone.
    #[test]
    fn another_duowave_local_marketplace_is_told() {
        let home = tempfile::tempdir().unwrap();
        let ours = home.path().join("data/claude-plugin");
        std::fs::create_dir_all(&ours).unwrap();
        assert_eq!(claude_plugged(home.path(), &ours), Plugged::Nobody, "Claude Code knows none");
        let list = home.path().join(".claude/plugins/known_marketplaces.json");
        std::fs::create_dir_all(list.parent().unwrap()).unwrap();
        let known =
            |path: &str| json!({ MARKETPLACE: { "source": { "source": "directory", "path": path } } }).to_string();
        std::fs::write(&list, known("/gone/test/claude-plugin")).unwrap();
        assert_eq!(claude_plugged(home.path(), &ours), Plugged::Elsewhere("/gone/test/claude-plugin".into()));
        std::fs::write(&list, known(&ours.display().to_string())).unwrap();
        assert_eq!(claude_plugged(home.path(), &ours), Plugged::Here, "ours");
        let installed = |plugins: Value| {
            let list = json!({ "version": 2, "plugins": plugins }).to_string();
            std::fs::write(home.path().join(".claude/plugins/installed_plugins.json"), list).unwrap();
        };
        installed(json!({ "other@shop": [] }));
        assert_eq!(
            claude_plugged(home.path(), &ours),
            Plugged::Nobody,
            "the marketplace is ours, the plugin is not in"
        );
        installed(json!({ "duowave@duowave-local": [{ "version": "1.3.0" }] }));
        assert_eq!(claude_plugged(home.path(), &ours), Plugged::Here);
    }

    /// «Подключить сюда»: the other DuoWave's plugin goes first, then this one's comes, from this folder.
    #[test]
    fn a_move_takes_the_other_one_out_and_puts_this_one_in() {
        let lines: Vec<String> = claude_commands("move", "/here").unwrap().iter().map(|args| args.join(" ")).collect();
        assert_eq!(
            lines,
            [
                "plugin uninstall duowave@duowave-local",
                "plugin marketplace remove duowave-local",
                "plugin marketplace add /here",
                "plugin install duowave@duowave-local"
            ]
        );
    }

    #[test]
    fn an_older_version_is_older() {
        assert!(older(FIRST_VERSION, PLUGIN_VERSION));
        assert!(older("1.0.9", "1.1.0") && older("0.9", "1.0.0") && older("x", "1.1.0"));
        assert!(!older("1.1.0", "1.1.0") && !older("1.2.0", "1.1.0") && !older("1.10.0", "1.9.0"));
    }
}
