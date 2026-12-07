//! DuoWave's settings for Hermes in the machine (docs/plans/own-agent/home-agent.md, stage 1). They go in as
//! Hermes's «managed scope»: the machine's init copies them from a read-only shared folder (`duowave-policy`) into
//! `/etc/hermes`, owned by root, and there they win over Hermes's own `config.yaml` and `.env` for the keys they name
//! (agent-box/init). Everything else in Hermes's home stays Hermes's and the person's.
//!
//! - The model is DuoWave's door at 127.0.0.1:7781 inside the machine, a relay to DuoWave over vsock: «Мозг» answers
//!   with its own key. The key Hermes sends there is a placeholder; no key of an outside service is in the machine.
//! - DuoWave's home line (`/mcp/home`) is its MCP server, through the same door; the Workshop's bench
//!   (`/mcp/workshop`) another, open while its key carries the right to build.
//! - The terminal runs inside the machine; dangerous commands wait for a yes (`approvals: manual`), never `off`.
//! - The API server listens on 127.0.0.1:8642 inside; DuoWave reaches it over vsock with the key it made.
//! - The skill `duowave-cards` (`CARDS_SKILL`): examples of DuoWave's cards, written into Hermes's home before each
//!   start (docs/plans/own-agent/result-cards.md, «Teaching the agent»).
//! - The skill `duowave-recipes` beside it: «Рецепты», the principles, recipes and examples every builder reads
//!   (docs/plans/widgets-apps.md, §3), written anew with it.

use std::path::Path;

use crate::plugins::recipes::Recipes;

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
         mcp_servers:\n  duowave:\n    url: {DOOR}/mcp/home\n  workshop:\n    url: {DOOR}/mcp/workshop\n"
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

/// The skill with the cards' examples. Hermes's model sees a skill's name and the start of its description, and
/// opens it only when it decides to: so the rules stay in the tools' descriptions and the task line, and the skill
/// only adds examples. The same file can be given to any Hermes or OpenClaw.
pub const CARDS_SKILL: &str = r#"---
name: duowave-cards
description: DuoWave cards: show_card and ask_choice, with examples
---

# Results as DuoWave cards

DuoWave, the voice hub of this home, gives you tasks with an id `dw-…` in the task line. Its MCP server is
`duowave`: its tools `show_card` and `ask_choice` (Hermes names them `mcp__duowave__show_card` and
`mcp__duowave__ask_choice`).

- **show_card** shows what you found as a card in the person's chat, before your final answer. It shows and does
  not wait. Each call replaces the task's card, so a card sent while you work can show progress («нашёл 2 из 5»).
- **ask_choice** asks the person to choose and waits: the answer is the option's words, or `silence`.
- A card's button sends you its own words when tapped: «Нажата кнопка «Сеансы» у «Тихий берег»». Then go on.
- Pictures and links: `https://` only. A picture is JPEG, PNG, WebP or GIF, up to 2 MB. Your own files may be named
  by their path in `/opt/data/DuoWave/` (the folders `Agent` and `Projects/<name>`).
- A wrong card comes back with its problems, one per line: fix them and send it again. After three wrong cards of a
  task, finish it with text.
- Still begin the final answer with its result in one or two short sentences: DuoWave says them aloud.

## Things found

```json
{"task": "dw-1a2b3c4d", "say": "Нашёл три фильма. Выше всех оценки у «Тихого берега».",
 "items": [
  {"title": "Тихий берег", "sub": "драма, 1 ч 52 мин", "value": "8,1",
   "picture": "https://example.com/poster-1.jpg", "link": "https://example.com/film/1", "button": "Сеансы"},
  {"title": "Звёздный почтальон", "sub": "фантастика, 2 ч 5 мин", "value": "7,6", "button": "Сеансы"},
  {"title": "Последний рейс", "sub": "триллер, 1 ч 40 мин", "value": "7,2", "button": "Сеансы"}]}
```

## Numbers and a trend

One number is drawn big; two to four are tiles. A trend with labels and up to 12 points is bars, else a line.

```json
{"task": "dw-1a2b3c4d", "say": "За ноябрь потрачено 12 400 рублей, на 8% меньше, чем в октябре.",
 "numbers": [{"label": "Потрачено", "value": "12 400 ₽", "change": {"text": "−8% к октябрю", "tone": "down"}}],
 "trend": {"points": [3100, 2800, 3600, 2900], "labels": ["1 нед", "2 нед", "3 нед", "4 нед"]}}
```

## A file you made

```json
{"task": "dw-1a2b3c4d", "say": "Сделал PDF со списком фильмов.",
 "file": {"path": "/opt/data/DuoWave/Agent/films.pdf", "title": "Фильмы на вечер"}}
```

## A choice before you go on

```json
{"task": "dw-1a2b3c4d", "question": "Какой сеанс?", "options": ["16:30", "19:30", "21:45"]}
```
"#;

/// The folder of the cards skill, and of «Рецепты» beside it.
const CARDS_FOLDER: &str = "duowave-cards";
const RECIPES_FOLDER: &str = "duowave-recipes";

/// DuoWave's skills into the agent's home: the cards' at `path` (its box's place: boxes.rs, `skill`) and «Рецепты» in
/// the folder beside it, written anew before each start: a change by the agent does not stay. `recipes` — this home's
/// (a newer one from the catalog reaches the agent at its next start).
pub fn write_skills(home: &Path, path: &str, recipes: &Recipes) -> std::io::Result<()> {
    let skill = home.join(path);
    if let Some(folder) = skill.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(&skill, CARDS_SKILL)?;
    let cards = skill.parent().filter(|folder| folder.file_name().is_some_and(|name| name == CARDS_FOLDER));
    match cards.and_then(Path::parent) {
        Some(skills) => write_recipes(&skills.join(RECIPES_FOLDER), recipes),
        None => Ok(()),
    }
}

/// «Рецепты» as a skill: its SKILL.md, the principles, the recipes and the examples. What was there goes first, so a
/// recipe the build no longer has is gone too; without principles nothing is written.
fn write_recipes(folder: &Path, recipes: &Recipes) -> std::io::Result<()> {
    if folder.is_dir() {
        std::fs::remove_dir_all(folder)?;
    }
    let Some(principles) = recipes.principles() else { return Ok(()) };
    let (ids, examples) = (recipes.ids(), recipes.examples());
    std::fs::create_dir_all(folder.join("recipes"))?;
    std::fs::write(folder.join("SKILL.md"), recipes_skill(&ids, &examples))?;
    std::fs::write(folder.join("principles.md"), principles)?;
    for id in &ids {
        if let Some(text) = recipes.recipe(id) {
            std::fs::write(folder.join("recipes").join(format!("{id}.md")), text)?;
        }
    }
    for name in &examples {
        for (path, text) in recipes.example_files(name) {
            let file = folder.join("examples").join(name).join(path);
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(file, text)?;
        }
    }
    Ok(())
}

/// The SKILL.md of «Рецепты»: when to read it and what is in its folder. Like the cards skill, its model sees the
/// name and the start of the description only.
fn recipes_skill(ids: &[String], examples: &[String]) -> String {
    let list = |names: &[String]| names.iter().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ");
    format!(
        "---\nname: {RECIPES_FOLDER}\ndescription: How DuoWave widgets, desks and apps should look\n---\n\n\
         # How DuoWave widgets, desks and apps look\n\n\
         Read this before you build a widget, a desk or an app for DuoWave, a card for `show_card` too. It holds \
         principles, not looks to choose from: a look starts from the task and from the home it goes to.\n\n\
         - `principles.md`: how a look starts from the task and the home. Read it first.\n\
         - `recipes/<id>.md`: a recipe for a kind of thing: {}.\n\
         - `examples/<name>/`: an app's files with the cards it returns: {}.\n\n\
         The words on a card come out in the home's language.\n",
        list(ids),
        list(examples)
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
            "  workshop:",
            "    url: http://127.0.0.1:7781/mcp/workshop",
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
    fn the_cards_skill_is_written_anew_before_each_start() {
        let dir = tempfile::tempdir().unwrap();
        let place = super::super::boxes::HERMES.skill;
        let skill = dir.path().join(place);
        std::fs::create_dir_all(skill.parent().unwrap()).unwrap();
        std::fs::write(&skill, "changed by the agent").unwrap();
        write_skills(dir.path(), place, &Recipes::built_in()).unwrap();
        let written = std::fs::read_to_string(&skill).unwrap();
        assert!(written.starts_with("---\nname: duowave-cards\n"), "{written}");
        let description = written.lines().find_map(|line| line.strip_prefix("description: ")).unwrap();
        assert!(description.chars().count() <= 60, "Hermes's model sees 60 characters of it: {description}");
        assert!(written.contains("show_card") && written.contains("ask_choice"));
    }

    /// «Рецепты» go beside the cards skill in both boxes, anew: whatever was in their folder before is gone.
    #[test]
    fn the_recipes_skill_is_written_beside_the_cards_skill_anew() {
        let recipes = Recipes::built_in();
        for kind in [super::super::boxes::HERMES, super::super::boxes::LIGHT] {
            let dir = tempfile::tempdir().unwrap();
            let skill = dir.path().join(kind.skill);
            let folder = skill.parent().unwrap().parent().unwrap().join(RECIPES_FOLDER);
            std::fs::create_dir_all(folder.join("recipes")).unwrap();
            std::fs::write(folder.join("recipes/old.md"), "a recipe the build no longer has").unwrap();
            write_skills(dir.path(), kind.skill, &recipes).unwrap();
            assert!(!folder.join("recipes/old.md").exists(), "{}", kind.id);
            if recipes.principles().is_none() {
                continue;
            }
            let written = std::fs::read_to_string(folder.join("SKILL.md")).unwrap();
            assert!(written.starts_with("---\nname: duowave-recipes\n"), "{written}");
            let description = written.lines().find_map(|line| line.strip_prefix("description: ")).unwrap();
            assert!(description.chars().count() <= 60, "its model sees 60 characters of it: {description}");
            assert_eq!(std::fs::read_to_string(folder.join("principles.md")).ok(), recipes.principles());
            for id in recipes.ids() {
                assert!(written.contains(&format!("`{id}`")), "{id} named");
                assert_eq!(std::fs::read_to_string(folder.join(format!("recipes/{id}.md"))).ok(), recipes.recipe(&id));
            }
            for name in recipes.examples() {
                assert!(folder.join(format!("examples/{name}/manifest.json")).is_file(), "{name}");
            }
        }
    }

    #[test]
    fn writes_both_files() {
        let dir = tempfile::tempdir().unwrap();
        write(&dir.path().join("policy"), "a-key").unwrap();
        assert!(std::fs::read_to_string(dir.path().join("policy/config.yaml")).unwrap().contains("provider: custom"));
        assert!(std::fs::read_to_string(dir.path().join("policy/.env")).unwrap().contains("API_SERVER_KEY=a-key"));
    }
}
