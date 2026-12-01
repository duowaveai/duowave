//! DuoWave's settings for Hermes in the machine (docs/plans/own-agent/home-agent.md, stage 1). They go in as
//! Hermes's «managed scope»: the machine's init copies them from a read-only shared folder (`duowave-policy`) into
//! `/etc/hermes`, owned by root, and there they win over Hermes's own `config.yaml` and `.env` for the keys they name
//! (agent-box/init). Everything else in Hermes's home stays Hermes's and the person's.
//!
//! - The model is DuoWave's door at 127.0.0.1:7781 inside the machine, a relay to DuoWave over vsock: «Мозг» answers
//!   with its own key. The key Hermes sends there is a placeholder; no key of an outside service is in the machine.
//! - DuoWave's home line (`/mcp/home`) is its MCP server, through the same door.
//! - The terminal runs inside the machine; dangerous commands wait for a yes (`approvals: manual`), never `off`.
//! - The API server listens on 127.0.0.1:8642 inside; DuoWave reaches it over vsock with the key it made.

use std::path::Path;

/// The door inside the machine (agent-box/init, port 7781).
pub const DOOR: &str = "http://127.0.0.1:7781";
/// The model Hermes asks for: «Мозг»'s smart model (crates/duowave-apps/src/mcp/agent_model.rs).
pub const MODEL: &str = "duowave/smart";
/// Hermes refuses a model under 64K; the aliases hide the real one, so the window is said here.
pub const CONTEXT: u64 = 131_072;
/// What Hermes sends to the door: the door knows the machine by its line, not by a key.
const PLACEHOLDER_KEY: &str = "duowave";

/// The managed `config.yaml`.
pub fn config_yaml() -> String {
    format!(
        "# DuoWave's settings for Hermes in its machine (crates/duowave-pc/src/own_agent/config.rs). Hermes's managed\n\
         # scope: they win over Hermes's own config.yaml for these keys only.\n\
         model:\n  provider: custom\n  base_url: {DOOR}/agent/v1\n  api_key: {PLACEHOLDER_KEY}\n  default: {MODEL}\n  \
         context_length: {CONTEXT}\n\
         terminal:\n  backend: local\n\
         approvals:\n  mode: manual\n\
         mcp_servers:\n  duowave:\n    url: {DOOR}/mcp/home\n"
    )
}

/// The managed `.env`: the API server inside and its key. No key of an outside service.
pub fn env_file(api_key: &str) -> String {
    format!(
        "# DuoWave's: no key of an outside service belongs here, DuoWave answers the model.\n\
         API_SERVER_ENABLED=true\n\
         API_SERVER_HOST=127.0.0.1\n\
         API_SERVER_PORT=8642\n\
         API_SERVER_KEY={api_key}\n"
    )
}

/// Both files into the folder the machine sees as `duowave-policy`.
pub fn write(policy: &Path, api_key: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(policy)?;
    crate::utils::files::owner_only(policy);
    std::fs::write(policy.join("config.yaml"), config_yaml())?;
    let env = policy.join(".env");
    std::fs::write(&env, env_file(api_key))?;
    crate::utils::files::owner_only(&env);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_duowave_for_everything_outside() {
        let yaml = config_yaml();
        for line in [
            "  provider: custom",
            "  base_url: http://127.0.0.1:7781/agent/v1",
            "  default: duowave/smart",
            "  context_length: 131072",
            "  backend: local",
            "  mode: manual",
            "    url: http://127.0.0.1:7781/mcp/home",
        ] {
            assert!(yaml.lines().any(|have| have == line), "{line:?} in\n{yaml}");
        }
    }

    #[test]
    fn the_env_holds_only_the_api_server() {
        let env = env_file("k".repeat(40).as_str());
        assert!(env.contains("API_SERVER_KEY=kkkk") && env.contains("API_SERVER_ENABLED=true"));
        assert!(!env.contains("OPENROUTER") && !env.contains("ANTHROPIC") && !env.contains("OPENAI"));
    }

    #[test]
    fn writes_both_files() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("policy"), "a-key").unwrap();
        assert!(std::fs::read_to_string(dir.path().join("policy/config.yaml")).unwrap().contains("provider: custom"));
        assert!(std::fs::read_to_string(dir.path().join("policy/.env")).unwrap().contains("API_SERVER_KEY=a-key"));
    }
}
