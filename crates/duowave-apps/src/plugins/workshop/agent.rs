//! The workshop's agent: «Мозг» with the workshop's profile — the strong model, the built-in skill
//! (docs/plugins/skill/) as its instructions in place of the household's character, and the workshop's tools: a
//! draft's files, the sandbox's check, run and phrase, the plugin's journal, the install. The same tools are the
//! gateway's MCP server for Claude Code (routes.rs, `/mcp/workshop`), where each takes the draft's id.

use std::sync::Arc;

use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::activity::By;
use super::Workshop;
use crate::config::ModelProfile;
use crate::dialog::llm::{LlmTool, ToolCall, ToolCallCut};
use crate::dialog::{DialogContext, DialogService, PhraseStream, ToolBox, ToolOutcome};
use crate::mcp::mcp_service::BuilderConnection;
use crate::plugins::history::{Author, Who};
use crate::plugins::recipes::Recipes;
use crate::settings::definitions::{BrainPick, WORKSHOP_AGENT};

/// The skill: what the agent knows from the start.
pub const SKILL: &str = include_str!("../../../../../docs/plugins/skill/SKILL.md");
/// The references it reads when it needs them (`docs`).
pub const AUTHORING: &str = include_str!("../../../../../docs/plugins/AUTHORING.md");
pub const STATION: &str = include_str!("../../../../../docs/plugins/skill/station.md");
pub const PANEL_SDK: &str = include_str!("../../../../../docs/plugins/panel-sdk.d.ts");
pub const CARDS: &str = include_str!("../../../../../docs/plugins/cards.md");
/// A window made to delight (a game): «Неоновая змейка», the built-in the agent learns windows from (`docs game`).
pub const GAME_PANEL: &str = include_str!("../../../../../packages/neon-snake/panel.js");
pub const GAME_STYLES: &str = include_str!("../../../../../packages/neon-snake/panel.css");
pub const GAME_MANIFEST: &str = include_str!("../../../../../packages/neon-snake/manifest.json");

/// Cards for the agent: the guide and the parts as the gateway knows them (src/bus/cards.rs) — one list for all.
pub fn cards_doc() -> String {
    let parts: Vec<String> =
        crate::bus::cards::PARTS.iter().map(|(name, what)| format!("- `{name}` — {what}")).collect();
    let scenes: Vec<String> =
        crate::bus::cards::SCENES.iter().map(|(name, what)| format!("- `{name}` — {what}")).collect();
    let sizes: Vec<String> =
        crate::bus::cards::BY_SIZE.iter().map(|(name, what)| format!("- `{name}` — {what}")).collect();
    format!(
        "{CARDS}\n{}\n\nThe look's scenes (`look.scene`): the desk draws only the skies, the decorations only a chat \
card:\n\n{}\n\nWhat a card shows at each size on the desk (`size`):\n\n{}\n",
        parts.join("\n"),
        scenes.join("\n"),
        sizes.join("\n")
    )
}

/// A game window to learn from: what makes it, then the whole built-in «Неоновая змейка» — its manifest, panel.js and
/// panel.css.
pub fn game_doc() -> String {
    format!(
        "# Окошко-игра: пример «Неоновая змейка» (встроенная)\n\n\
Игра, своё рисование, живая графика — окошко (`panel.js`), не карточка. Что делает её красивой и живой:\n\n\
- Плитка стола стоит в рамке стола, как всё на столе: стекло в «Стекле», сплошная в «Минимале», название мелко \
сверху. Своей рамки, фона, тени и свечения у плитки нет, `bare` стол больше не слушает. В рамке уже что-то движется \
(змейка играет сама), рядом рекорд и кнопка «Играть» → `usePanelState().go(id)`.\n\
- Размеры плитки на сетке стола (клетка 76 точек, зазор 16): small 168 × 168, wide 352 × 168, tall 168 × 352, \
large 352 × 352. `size` в `desk.widgets` — в каком она встаёт, `sizes` — какие берёт (без него small, wide и large). \
Стол говорит плитке её размер и коробку. Коробка не растёт, что выше, листается внутри. Рисуйте под каждый размер.\n\
- Сама игра — раздел `sections: [{{ id, title, icon, Screen, nav: \"link\" }}]`, его открывает `go`. Человек может \
поставить его и в меню пульта: короткое имя для кнопки внизу — `contributes.panel.menu.short`.\n\
- Холст в разделе по ширине окошка (высоту окошко берёт по содержимому, а с `contributes.panel.menu.fill` она равна \
месту страницы): ширина × доля, с пределами; на плитке по её коробке; `devicePixelRatio`.\n\
- Один цикл `requestAnimationFrame` (60 кадров в игре, 30 на плитке), стоп при `document.hidden`.\n\
- Сети у окошка нет (`connect-src 'none'`): 3D и эффекты — своим кодом на canvas, без библиотек.\n\
- Управление: стрелки и WASD (окошко слышит клавиши в фокусе — подсказка «нажмите на поле»), свайпы, кнопки на \
экране; пробел — пауза; пауза, когда окошко теряет фокус.\n\
- Звук — WebAudio после первого нажатия, короткие ноты синтезом, кнопка «без звука».\n\
- Свои цвета живут внутри игры: поле, фишки, текст, кнопки и текст на них, так игра одинакова в светлой и тёмной \
теме; свет, искры, тряска при ошибке; панели и кнопки поверх холста. Рамка и фон плитки — стола. Неон — вид этой \
змейки, а не правило: вид своей игры начинается с её задачи и дома — принципы в «Рецептах» (`docs` «principles»).\n\
- Рекорд и данные — в `backend.js` через `useApi(id).call`: функция чтения ничего не пишет, пишет функция действия.\n\
- Тексты — словарём `{{ ru: {{…}}, en: {{…}} }}`: в компонентах `useT(T)`, подписи раздела и плитки в `definePlugin` — \
`t(T, key)` из SDK; в манифесте — `languages` и `locales.en` (`docs`, тема `authoring`, «Языки»).\n\n\
## manifest.json\n\n```json\n{GAME_MANIFEST}```\n\n## panel.js\n\n```js\n{GAME_PANEL}```\n\n## panel.css\n\n\
```css\n{GAME_STYLES}```\n"
    )
}
pub const THEMES: &str = include_str!("../../../../../docs/design/glass/THEMES.md");

/// Examples the agent picks from itself (`docs` «examples», owner 22.11: not every app grows out of one template): what
/// each shows, then, by `name`, its files. The model builds its own thing by the rules, looking at those close to the
/// request — never a copy of one.
pub const EXAMPLES: &[(&str, &str)] = &[
    ("quiz", "игра голосом на колонке: вопросы, ходы, таймер «Время вышло!», счёт в kv"),
    ("games", "игры-разговоры, где ведёт модель (`model` + `continue`): без окошка"),
    ("snake", "окошко-игра «Неоновая змейка»: canvas, плитка в рамке стола по размерам, раздел «Играть», клавиши, свайпы, звук"),
    ("midi", "окошко с уроком и клавиатурой: своё рисование, ввод тоньше кнопок, звук, только компьютер"),
    ("folders", "окошко-альбом из домашней папки: фото дня на карточке, листание в окошке"),
    ("widget", "простая карточка: число, подпись, кнопка, память в kv"),
    ("weather", "карточка с сетью: данные из интернета, пример ответа, небо по погоде и времени суток"),
    ("currency", "карточка с числами и линией из сети"),
    ("shopping", "список голосом и карточкой: фразы, инструменты для «Мышления», строки и кнопки"),
    ("plugin", "навык: фраза колонке и инструмент для модели"),
];

/// The `docs` «examples»: without a name, the list; with one, that example's files as they are. «Рецепты»'s examples
/// here are the build's; the agent's tool reads this home's (`docs`).
pub fn examples_doc(name: &str) -> String {
    examples_doc_in(&Recipes::built_in(), name)
}

/// The `docs` «examples» with the examples of these «Рецепты»: a built-in example's name wins.
pub fn examples_doc_in(recipes: &Recipes, name: &str) -> String {
    let name = name.trim();
    let files = |files: Vec<(String, String)>| {
        files.into_iter().map(|(path, text)| format!("## {path}\n\n```\n{text}```\n")).collect::<Vec<_>>().join("\n")
    };
    let built_in = |id: &str| {
        let found: Vec<(String, String)> = ["manifest.json", "backend.js", "panel.js", "panel.css"]
            .into_iter()
            .filter_map(|file| {
                crate::plugins::bundled::embedded_text(&format!("{id}/{file}")).map(|text| (file.to_string(), text))
            })
            .collect();
        files(found)
    };
    let body = match name {
        "quiz" => files(super::templates::quiz("example", "Викторина на время")),
        "midi" => files(super::templates::midi("example", "Учитель на MIDI-клавиатуре")),
        "folders" => files(super::templates::folders("example", "Фотоальбом")),
        "widget" => files(super::templates::widget("example", "Отметки")),
        "plugin" => files(super::templates::plugin("example", "Привет")),
        "snake" => return game_doc(),
        id @ ("games" | "weather" | "currency" | "shopping") => built_in(id),
        _ => {
            let found = recipes.example_files(name);
            if found.is_empty() {
                return examples_list(recipes);
            }
            let about = recipes.example_about(name).map(|about| format!("{about}\n\n")).unwrap_or_default();
            return format!("# Пример «{name}» из «Рецептов»\n\n{about}{}", files(found));
        }
    };
    format!("# Пример «{name}»\n\n{body}")
}

/// The examples: the built-in ones, then «Рецепты»'s, each with what it shows.
fn examples_list(recipes: &Recipes) -> String {
    let mut list: Vec<String> = EXAMPLES.iter().map(|(name, what)| format!("- `{name}` — {what}")).collect();
    for name in recipes.examples().into_iter().filter(|name| !EXAMPLES.iter().any(|(known, _)| known == name)) {
        let about = recipes.example_about(&name).unwrap_or_default();
        list.push(format!("- `{name}` — из «Рецептов»: {about}"));
    }
    format!(
        "# Примеры\n\nНе заготовки, а примеры: посмотри те, что ближе к просьбе (`docs` с topic «examples» и name), \
и собери своё по правилам — не копию одного. Вид начинается с задачи и дома: принципы — `docs` «principles».\n\n{}\n",
        list.join("\n")
    )
}

/// A topic of the `docs` tool, read when the agent asks: the references, and «Рецепты» from this home's installed
/// package, the build's where it has none.
pub fn docs(workshop: &Workshop, topic: &str, name: &str) -> String {
    match topic.trim() {
        "station" => STATION.to_string(),
        "cards" => cards_doc(),
        "panel" => PANEL_SDK.to_string(),
        "game" => game_doc(),
        "themes" => THEMES.to_string(),
        "examples" => examples_doc_in(&Recipes::of(workshop.host()), name),
        "principles" => Recipes::of(workshop.host())
            .principles()
            .unwrap_or_else(|| "Принципов в «Рецептах» этого дома нет.".to_string()),
        // `recipes` with a recipe's id as the name: this home's, a recipe the shelf added too.
        "recipes" => recipe_doc(&Recipes::of(workshop.host()), name.trim()),
        "connections" => connections_doc(&workshop.connections()),
        "skill" => skill_doc(workshop, name),
        topic if topic.starts_with("recipes/") => {
            recipe_doc(&Recipes::of(workshop.host()), topic.trim_start_matches("recipes/"))
        }
        _ => AUTHORING.to_string(),
    }
}

/// Skills the builder is not told of in its prompt: this text is the first, «Рецепты» has topics of its own.
const SKILLS_UNLISTED: &[&str] = &["duowave-plugin-authoring", crate::agent_skills::RECIPES];

/// A skill of the home as the builder reads it (`docs` «skill»): `name` is the skill's name, or its name and a file
/// of it after a slash. Its `SKILL.md` names its other files.
fn skill_doc(workshop: &Workshop, name: &str) -> String {
    let Some(store) = workshop.skills() else { return "Скиллов здесь нет.".to_string() };
    let (skill, path) = match name.trim().split_once('/') {
        Some((skill, path)) => (skill, Some(path)),
        None => (name.trim(), None),
    };
    match store.opened(skill, path) {
        Ok(text) => text.replace("skill_open with file", &format!("docs, topic «skill», name «{skill}/<file>»")),
        Err(why) => why.replace("skills_list names them", "the builder's prompt names them"),
    }
}

/// The home's skills in the builder's «Дом»: each by name and what it is for. None when the home has none to tell.
pub(crate) fn skills_line(workshop: &Workshop) -> String {
    let Some(store) = workshop.skills() else { return String::new() };
    let named: Vec<String> = store
        .on()
        .into_iter()
        // Which kind of answer a task gets is not the builder's to choose: it was given a thing to build.
        .filter(|skill| skill.answer.is_none() && !SKILLS_UNLISTED.contains(&skill.name.as_str()))
        .map(|skill| format!("`{}` ({})", skill.name, skill.description))
        .collect();
    if named.is_empty() {
        return String::new();
    }
    format!(
        "\n\nThe home's skills: {}. If the request is about one of them, read it: docs with topic «skill» and name the skill's name.",
        named.join(", ")
    )
}

/// The home's MCP connections as a builder reads them (`docs` «connections»): how an app calls one over the bus, and
/// each connection with its tools and their arguments. A connection closed to apps is named so the builder can ask
/// the owner to open it, never to go around it with `net:`.
pub fn connections_doc(connections: &[BuilderConnection]) -> String {
    let mut text = String::from(
        "The home's MCP connections. An app calls a connection's tool over the bus, never over the network itself:\n\
\n\
    const result = await host.bus.call(\"mcp/<id>\", \"<tool>\", { ...arguments });\n\
\n\
- permissions: \"call:mcp/<id>\" (all its tools) or \"call:mcp/<id>/<tool>\" (one). No \"net:\" for the connection's \
host: DuoWave calls the server with the home's own keys, the app never sees them, and the person is asked the first \
time.\n\
- The arguments are the tool's JSON Schema below, names and types exactly; a wrong one comes back as the server's \
error.\n\
- The answer is MCP's: content (a list of parts, text in content[i].text), structuredContent when the server gives \
one, isError. A refusal or a failure throws: catch it and show a short line, not the server's words as they are.\n\
- A connection for admins only makes the app's widgets admins' only.\n\
- Calls take up to 15 s: call from a scheduled function or a button, keep the answer in kv, draw from kv.\n",
    );
    if connections.is_empty() {
        text.push_str("\nThis home has no connections switched on.\n");
        return text;
    }
    for connection in connections {
        let host = connection.host.as_deref().map(|host| format!(", {host}")).unwrap_or_default();
        let admins = if connection.admin_only { ", admins only" } else { "" };
        text.push_str(&format!("\n## mcp/{} — {}{host}{admins}\n", connection.id, connection.title));
        if !connection.apps {
            text.push_str(
                "Closed to apps: «Приложениям можно» is off. Ask the owner to turn it on in «Подключения»; until \
then do not use it.\n",
            );
            continue;
        }
        if connection.tools.is_empty() {
            text.push_str("Not on the line now: its tools are not known.\n");
            continue;
        }
        for tool in &connection.tools {
            let about = tool.about.split_whitespace().collect::<Vec<_>>().join(" ");
            text.push_str(&format!("- {}: {about}\n  arguments: {}\n", tool.name, tool.input));
        }
    }
    text
}

/// The check's lines for a draft that reaches a connection's host with `net:`: the bus, with its right, instead.
pub fn connection_warnings(hosts: &[String], connections: &[BuilderConnection]) -> Vec<String> {
    hosts
        .iter()
        .filter_map(|host| {
            let host = host.trim().to_ascii_lowercase();
            let connection = connections.iter().find(|connection| connection.host.as_deref() == Some(host.as_str()))?;
            Some(crate::tr!(plugins::net_host_leads, host = host, title = connection.title, id = connection.id))
        })
        .collect()
}

/// A recipe by its id; another name, the recipes there are.
fn recipe_doc(recipes: &Recipes, id: &str) -> String {
    if let Some(text) = recipes.recipe(id) {
        return text;
    }
    let ids: Vec<String> = recipes.ids().into_iter().map(|id| format!("«recipes/{id}»")).collect();
    match (id.is_empty(), ids.is_empty()) {
        (_, true) => "Рецептов в «Рецептах» этого дома нет.".to_string(),
        (true, false) => format!("Рецепты: {}.", ids.join(", ")),
        (false, false) => format!("Рецепта «{id}» нет. Есть: {}.", ids.join(", ")),
    }
}

/// The `docs` tool's topics: the references, «Рецепты»'s principles and each of its recipes.
fn docs_topics() -> Vec<String> {
    let mut topics: Vec<String> = [
        "authoring",
        "station",
        "cards",
        "panel",
        "game",
        "themes",
        "examples",
        "principles",
        "recipes",
        "connections",
        "skill",
        "home",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    topics.extend(Recipes::built_in().ids().into_iter().map(|id| format!("recipes/{id}")));
    topics
}

/// What the `docs` tool says of itself: the topics, the examples by name and the recipes by id.
fn docs_description() -> String {
    let recipes = Recipes::built_in();
    let mut examples: Vec<String> = EXAMPLES.iter().map(|(name, _)| name.to_string()).collect();
    for name in recipes.examples() {
        if !examples.contains(&name) {
            examples.push(name);
        }
    }
    let ids = recipes.ids();
    let recipes_line = if ids.is_empty() {
        String::new()
    } else {
        format!(
            "; recipes/<id> — a recipe for a kind of thing ({}); recipes (name: a recipe id) — this home's recipes",
            ids.join(", ")
        )
    };
    format!(
        "Reference: home — the home the draft goes to (its theme, the neighbours on the desk and their looks, the looks \
its latest things wear, its themes): read it with principles before choosing a look; principles — how a look starts \
from the task and the home, read before the first file of a widget, a desk or an app{recipes_line}; authoring — the manifest, Host API, bus, limits; station — what the speaker can do; \
cards — widget cards, their parts, the desk's frame and four sizes, a background by meaning (a sky, a picture of the \
content) and when a window is needed (window.html, or panel.js for the SDK); panel — the panel SDK (panel.js); game — an example of a fine game window (all of «Неоновая змейка»; its neon is its own \
look, not a rule); examples — examples to build from, not templates: the list, and with `name` that example's files \
({}); themes — the theme contract: three colours of a mode, a backdrop from the panel's scenes, the palette; \
connections — the home's MCP connections (DeepWiki, a calendar, …) with their tools' arguments: read it before an app \
uses a service the home is connected to, and call it over the bus, never with net:; skill (name: a skill's name, or \
its name/a file of it) — one of the home's skills the prompt names.",
        examples.join(", ")
    )
}

/// Rounds of tool calls in one answer of the agent: an app written in parts and checked takes many.
const ROUNDS: usize = 40;
/// The time for one answer's tool rounds.
const BUDGET_MS: u64 = 30 * 60_000;
/// Times one answer's steps are asked again when the connection broke them (after 3, 10 and 30 s): about a minute
/// of a network gone.
const RETRIES: usize = 3;
/// One round may write nothing this long at the least: the model writes a file in one call, and a streamed call comes
/// only whole (LLM_TIMEOUT_MS, 10 s, cut such rounds off).
pub const ROUND_MS: u64 = 10 * 60_000;
/// A slow model's pace, milliseconds a token (25 tokens a second): a round that writes WORKSHOP_MAX_TOKENS whole may
/// take this long for each.
pub const MS_PER_TOKEN: u64 = 40;
/// What a tool's answer gives the model at most.
const ANSWER: usize = 24 * 1024;

/// How long one round may write nothing: a whole answer of `max_tokens` at a slow model's pace, ROUND_MS at the least.
pub fn round_ms(max_tokens: u32) -> u64 {
    (u64::from(max_tokens) * MS_PER_TOKEN).max(ROUND_MS)
}

/// Words of the person added to the work on the way, as the agent reads them (the background's rules say what they
/// are: make.rs, `BACKGROUND_RULES`).
pub const AFTER: &str = "Вдогонку: ";

/// What the agent hears when its turn ran out of tokens in a call (a whole file did not fit in one answer): the call
/// did not run, and the rounds go on.
pub fn cut_note(cut: &ToolCallCut) -> String {
    let file = cut.path.as_deref().map(|path| format!(" ({path})")).unwrap_or_default();
    format!(
        "Gateway: your last answer was cut off in the call {}{file}: it did not fit in the answer's length limit. The \
call did not run, and the file is unchanged. Write a big file in parts: the first part with write_file, the next ones \
with append_file, 100–200 lines a call; change a big file in parts with edit_file. Go on from what is not written.",
        cut.tool
    )
}

/// What the agent hears when its turn ran out of tokens before it called anything: it thought the whole thing through
/// or wrote the code in its words, and nothing was written (19.11, a game: 16 000 tokens, no file; 06.12, a widget on
/// GLM 5.3: the files drafted whole in the reasoning, 15 998 tokens of 16 000).
pub(crate) const CUT_ANSWER: &str =
    "Gateway: your last answer was cut off at the length limit before you called any tool: \
nothing is written. Do not think the whole work through at once, and do not compose code in the answer or in your \
thinking: write the files with the tools at once, in parts: the first part with write_file, the next ones with \
append_file, 100–200 lines a call. Begin with a simple working version, then improve it.";

/// The skill without its front matter (the lines between the first two `---`).
pub fn skill_text() -> &'static str {
    SKILL
        .strip_prefix("---")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map(|(_, body)| body.trim_start())
        .unwrap_or(SKILL)
}

fn schema(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required })
}

/// The workshop's tools. `with_draft`: each takes the draft's id (the MCP server); without it the chat is bound to one.
pub fn tools(with_draft: bool) -> Vec<LlmTool> {
    let draft = |mut properties: Value, required: &[&str]| {
        let mut required: Vec<&str> = required.to_vec();
        if with_draft {
            properties["draft"] =
                json!({ "type": "string", "description": "The draft's id: from list_drafts or new_draft's answer" });
            required.insert(0, "draft");
        }
        schema(properties, &required)
    };
    let mut tools = vec![
        LlmTool {
            name: "draft_files".into(),
            description: "The draft's files with sizes, the package kind, its version and what is installed on the gateway.".into(),
            parameters: draft(json!({}), &[]),
        },
        LlmTool {
            name: "read_file".into(),
            description: "Read a draft file: manifest.json, backend.js, window.html, panel.js, panel.css, README.md, SKILL.md or assets/….".into(),
            parameters: draft(json!({ "path": { "type": "string" } }), &["path"]),
        },
        LlmTool {
            name: "write_file".into(),
            description: "Write a whole draft file (create or replace). A big file (a window.html or panel.js window, a long backend.js) goes in parts: the first here, the next ones by append_file, 100–200 lines a call — a long file does not fit one answer. Change a big ready file with edit_file. Then check.".into(),
            parameters: draft(json!({ "path": { "type": "string" }, "content": { "type": "string" } }), &["path", "content"]),
        },
        LlmTool {
            name: "append_file".into(),
            description: "Append a part to the end of a draft file, on a new line (creates a missing file). A big file: the first part by write_file, the next ones here, 100–200 lines a call. After the last part — check.".into(),
            parameters: draft(
                json!({
                    "path": { "type": "string" },
                    "content": { "type": "string", "description": "The file's next part" }
                }),
                &["path", "content"],
            ),
        },
        LlmTool {
            name: "edit_file".into(),
            description: "Edit a draft file: replace old with new. old is an exact piece of the file (indentation too), found once; add lines around it if it repeats. One edit a call. Then check.".into(),
            parameters: draft(
                json!({
                    "path": { "type": "string" },
                    "old": { "type": "string", "description": "An exact piece found once in the file" },
                    "new": { "type": "string", "description": "What replaces it" }
                }),
                &["path", "old", "new"],
            ),
        },
        LlmTool {
            name: "delete_file".into(),
            description: "Delete a draft file.".into(),
            parameters: draft(json!({ "path": { "type": "string" } }), &["path"]),
        },
        LlmTool {
            name: "check".into(),
            description: "Check the draft: the manifest, the code loading in the sandbox, every function in place, what a speaker will not play (http, AAC).".into(),
            parameters: draft(json!({}), &[]),
        },
        LlmTool {
            name: "run_function".into(),
            description: "Run a backend.js function in the sandbox with an input: its result, log, what it would say, storage. example: true — network answers from examples.json, no network: so the tile and «Примерка» show the draft before «да».".into(),
            parameters: draft(
                json!({
                    "function": { "type": "string" },
                    "input": { "type": "object", "description": "The function's argument" },
                    "example": { "type": "boolean", "description": "On the example (examples.json), no network" }
                }),
                &["function"],
            ),
        },
        LlmTool {
            name: "try_phrase".into(),
            description: "Run a phrase as the router hears it: which manifest phrase matched, the slots, what would go to the speaker (speech, play, links), warnings. example: true — on the example, no network.".into(),
            parameters: draft(
                json!({
                    "text": { "type": "string", "description": "Like «Алиса, включи радио джаз»" },
                    "example": { "type": "boolean", "description": "On the example (examples.json), no network" }
                }),
                &["text"],
            ),
        },
        LlmTool {
            name: "plugin_journal".into(),
            description: "The installed plugin's journal: its console, calls and errors, what the speaker said of its streams (started playing, silent).".into(),
            parameters: draft(json!({}), &[]),
        },
        LlmTool {
            name: "install".into(),
            description: "Install the draft as a new version beside the old one and restart the plugin; if it does not come up, the old one works. The admin approves the first install and new rights in the panel.".into(),
            parameters: draft(json!({}), &[]),
        },
        LlmTool {
            name: "history".into(),
            description: "The draft's history, newest first: id, when, who, what was asked, version, labels (draft, installed).".into(),
            parameters: draft(json!({}), &[]),
        },
        LlmTool {
            name: "show_version".into(),
            description: "A history record: its files, or one file (path) as it was then. record — the id or its first 7 characters.".into(),
            parameters: draft(json!({ "record": { "type": "string" }, "path": { "type": "string" } }), &["record"]),
        },
        LlmTool {
            name: "compare".into(),
            description: "The difference between a history record (from) and the draft now or another record (to): files, lines, rights and manifest phrases.".into(),
            parameters: draft(json!({ "from": { "type": "string" }, "to": { "type": "string" } }), &["from"]),
        },
        LlmTool {
            name: "restore_step".into(),
            description: "Bring the draft back to a history record as a new step, so it can be undone. «Верни как было до этого» — the step before the last.".into(),
            parameters: draft(json!({ "record": { "type": "string" } }), &["record"]),
        },
        LlmTool {
            name: "merge".into(),
            description: "Merge a history record into the draft: what merges by itself is in the draft; conflicts are yours (merge_state). For «Возьми из версии от вторника …».".into(),
            parameters: draft(json!({ "record": { "type": "string" } }), &["record"]),
        },
        LlmTool {
            name: "merge_state".into(),
            description: "The merge in progress: why you, the conflicting files and their three versions — base, ours (the draft), theirs. path — one file.".into(),
            parameters: draft(json!({ "path": { "type": "string" } }), &[]),
        },
        LlmTool {
            name: "finish_merge".into(),
            description: "Finish the merge: checks the draft and records a step with both sides. check first.".into(),
            parameters: draft(json!({}), &[]),
        },
        LlmTool {
            name: "ask_owner".into(),
            description: "Ask the owner when the meaning does not tell what to keep in a merge: a question and 2–4 options. The merge waits for the answer — do not guess.".into(),
            parameters: draft(
                json!({
                    "question": { "type": "string" },
                    "options": { "type": "array", "items": { "type": "string" } }
                }),
                &["question", "options"],
            ),
        },
        LlmTool {
            name: "docs".into(),
            description: docs_description(),
            parameters: schema(
                json!({
                    "topic": { "type": "string", "enum": docs_topics() },
                    "name": { "type": "string", "description": "examples: which example's files; recipes: a recipe id; skill: a skill's name, or name/file" }
                }),
                &["topic"],
            ),
        },
    ];
    if with_draft {
        tools.push(LlmTool {
            name: "list_drafts".into(),
            description: "The workshop's drafts.".into(),
            parameters: schema(json!({}), &[]),
        });
        tools.push(LlmTool {
            name: "new_draft".into(),
            description: "A new draft: from a template (kind plugin; game — a blank game; quiz — a quiz with a turn timer «Время вышло!»; midi — a MIDI keyboard teacher; folders; theme), from an API description (openapi — an OpenAPI JSON document) or from an own installed package (draft — its id). The workshop gives the new draft's id — a random «p-» and 12 characters 0–9 a–f — in the answer (field id); call the tools with it. The name goes in title.".into(),
            parameters: schema(
                json!({
                    "draft": { "type": "string", "description": "Only to open an own installed package; none for a new one" },
                    "kind": { "type": "string", "enum": ["plugin", "game", "quiz", "midi", "folders", "theme"] },
                    "title": { "type": "string" },
                    "openapi": { "type": "string", "description": "An OpenAPI document in JSON" }
                }),
                &[],
            ),
        });
    }
    tools
}

fn text_of(value: &impl serde::Serialize) -> String {
    let text = serde_json::to_string_pretty(value).unwrap_or_default();
    if text.len() <= ANSWER {
        return text;
    }
    let mut end = ANSWER;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

/// A piece added at the end of a draft's file, on a new line; a file not there yet begins with it. A big file is
/// written so, in parts: whole, it may not fit in one answer of the model (the turn is cut off at its output limit in
/// the middle of the call, and the cut call is not run).
pub fn append(workshop: &Workshop, draft: &str, path: &str, piece: &str) -> Result<(), String> {
    if piece.is_empty() {
        return Err("content пустой: какой кусок дописать?".into());
    }
    let mut text = match workshop.read(draft, path) {
        Ok(text) => text,
        Err(error) if error.status == axum::http::StatusCode::NOT_FOUND => String::new(),
        Err(error) => return Err(error.message),
    };
    if !text.is_empty() && !text.ends_with('\n') && !piece.starts_with('\n') {
        text.push('\n');
    }
    text.push_str(piece);
    workshop.write(draft, path, &text).map(|_| ()).map_err(|error| error.message)
}

/// A piece of a draft's file replaced: `old` must be there exactly once — a model that rewrites a big file whole runs
/// out of its answer (Claude stops at its token limit in the middle of the call, and the cut call is not run).
pub fn edit(workshop: &Workshop, draft: &str, path: &str, old: &str, new: &str) -> Result<(), String> {
    if old.is_empty() {
        return Err("old пустой: какой кусок заменить? Новый файл — write_file.".into());
    }
    let text = workshop.read(draft, path).map_err(|error| error.message)?;
    match text.matches(old).count() {
        0 => Err(format!("В {path} нет такого куска: прочитай файл (read_file) и возьми кусок точно, с отступами.")),
        1 => workshop.write(draft, path, &text.replacen(old, new, 1)).map(|_| ()).map_err(|error| error.message),
        many => Err(format!("В {path} такой кусок встречается {many} раз: добавь строки вокруг, чтобы он был один.")),
    }
}

/// Runs a workshop tool for a draft; its answer as the model reads it, and whether it failed.
pub async fn run_tool(workshop: &Workshop, draft: &str, name: &str, input: &Map<String, Value>) -> (String, bool) {
    let field = |key: &str| input.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
    let trying = match input.get("example").and_then(Value::as_bool) {
        Some(true) => super::Trying::example(),
        _ => super::Trying::default(),
    };
    let answer: Result<String, String> = match name {
        "draft_files" => workshop.draft(draft).map(|view| text_of(&view)).map_err(|error| error.message),
        "read_file" => workshop.read(draft, &field("path")).map_err(|error| error.message),
        "write_file" => workshop
            .write(draft, &field("path"), &field("content"))
            .map(|_| format!("Записан {}. Теперь check.", field("path")))
            .map_err(|error| error.message),
        "append_file" => append(workshop, draft, &field("path"), &field("content"))
            .map(|_| format!("Дописан {}. Дальше — следующий кусок или check.", field("path"))),
        "edit_file" => edit(workshop, draft, &field("path"), &field("old"), &field("new"))
            .map(|_| format!("Поправлен {}. Теперь check.", field("path"))),
        "delete_file" => {
            workshop.delete_file(draft, &field("path")).map(|_| "Удалён.".into()).map_err(|error| error.message)
        }
        "check" => workshop.check(draft).await.map(|report| text_of(&report)).map_err(|error| error.message),
        "run_function" => workshop
            .run(draft, &field("function"), input.get("input").cloned().unwrap_or_else(|| json!({})), &trying)
            .await
            .map(|report| text_of(&report))
            .map_err(|error| error.message),
        "try_phrase" => workshop
            .try_phrase(draft, &field("text"), &trying)
            .await
            .map(|report| text_of(&report))
            .map_err(|error| error.message),
        "plugin_journal" => Ok(text_of(&workshop.journal(draft))),
        // The agent never approves: the first install and new rights wait for the admin in the panel.
        "install" => workshop
            .install(draft, false, &Map::new(), None)
            .await
            .map(|report| text_of(&report))
            .map_err(|error| error.message),
        "history" => history_text(workshop, draft),
        "show_version" => show_version(workshop, draft, &field("record"), input.get("path").and_then(Value::as_str)),
        "compare" => compare_text(workshop, draft, &field("from"), input.get("to").and_then(Value::as_str)),
        "restore_step" => workshop
            .restore_step(draft, &field("record"), Author { who: Who::Agent, name: None, via: None })
            .map(|_| format!("Черновик возвращён к записи {}. Теперь check.", field("record")))
            .map_err(|error| error.message),
        "merge" => merge_tool(workshop, draft, &field("record")).await,
        "merge_state" => workshop
            .merge_files(draft, input.get("path").and_then(Value::as_str))
            .map(|state| text_of(&state))
            .map_err(|error| error.message),
        "finish_merge" => workshop.finish_merge(draft).await.map_err(|error| error.message),
        "ask_owner" => {
            let options: Vec<String> = input
                .get("options")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect();
            workshop.ask_owner(draft, &field("question"), options).map_err(|error| error.message)
        }
        // The home the draft goes to: a builder at the bench never reads the Workshop's own instructions.
        "docs" if field("topic").trim() == "home" => Ok(home_of(workshop, draft)),
        "docs" => Ok(docs(workshop, &field("topic"), &field("name"))),
        "list_drafts" => Ok(text_of(&workshop.drafts())),
        "new_draft" => {
            let kind = input.get("kind").and_then(Value::as_str);
            let title = input.get("title").and_then(Value::as_str);
            let openapi = input.get("openapi").and_then(Value::as_str);
            // A package of one's own opens under its id; a new draft gets a random one.
            let own = kind.is_none() && openapi.is_none() && workshop.host().installed(draft).is_some();
            let id = if own { Ok(draft.to_string()) } else { workshop.new_draft_id(Some(draft)) };
            // The home comes with the new draft (the owner's word of 12.12): the looks around it are read before its
            // own is chosen.
            id.and_then(|id| workshop.create(&id, kind, title, openapi))
                .map(|view| format!("{}\n\n{}", text_of(&view), home_of(workshop, &view.id)))
                .map_err(|error| error.message)
        }
        other => Err(format!("нет инструмента {other}")),
    };
    match answer {
        Ok(text) => (text, false),
        Err(error) => (format!("error: {error}"), true),
    }
}

/// The home a draft goes to, as a builder reads it from `docs` «home» and with its new draft: the theme of whoever
/// asked, the neighbours and their looks, the home's latest looks or its themes (home.rs).
fn home_of(workshop: &Workshop, draft: &str) -> String {
    let who = workshop.kept_card(draft).and_then(|card| card.who);
    format!(
        "The home it goes to — read it before choosing its look; the look comes from the task, the theme and the \
person's words, not from habit:\n{}",
        super::home::section(workshop, draft, who.as_deref())
    )
}

/// The tools a builder at the bench may not call (docs/plans/widgets-apps.md, §10): what installs, or rewrites the
/// history of what is installed. The owner does these, after «да» in «Примерка».
pub const OWNER_ONLY: &[&str] = &["install", "restore_step", "merge", "finish_merge"];
/// What a builder reads of an installed plugin's journal: its last lines, each this long at most.
const BUILDER_JOURNAL_LINES: usize = 50;
const BUILDER_JOURNAL_CHARS: usize = 200;

/// The bench's tools for a builder: the workshop's, without `OWNER_ONLY`. `with_draft`: each takes the draft's id; a
/// build's own key works on one draft, so its tools take none.
pub fn builder_tools(with_draft: bool) -> Vec<LlmTool> {
    tools(with_draft).into_iter().filter(|tool| !OWNER_ONLY.contains(&tool.name.as_str())).collect()
}

/// Runs a tool for a builder at the bench. `scope`: the draft a build's own key is bound to; the builder never installs,
/// tries functions and phrases only on the draft's examples, and reads the journal masked.
pub async fn run_builder_tool(
    workshop: &Arc<Workshop>,
    draft: &str,
    name: &str,
    input: &Map<String, Value>,
    scope: Option<&str>,
) -> (String, bool) {
    if OWNER_ONLY.contains(&name) {
        let refused = crate::tr!(plugins::only_owner_installs);
        return (format!("error: {refused}"), true);
    }
    if let Some(own) = scope {
        // `docs` takes no draft; the rest work on the build's own draft only.
        let elsewhere = matches!(name, "list_drafts" | "new_draft") || (name != "docs" && draft != own);
        if elsewhere {
            return (format!("error: {}", crate::tr!(plugins::this_build_is, draft = own)), true);
        }
    }
    match name {
        "run_function" | "try_phrase" => {
            let mut input = input.clone();
            input.insert("example".into(), Value::Bool(true));
            run_tool(workshop, draft, name, &input).await
        }
        "plugin_journal" => (text_of(&builder_journal(workshop.journal(draft))), false),
        _ => run_tool(workshop, draft, name, input).await,
    }
}

/// The journal as a builder reads it (the owner's choice, 08.12): only the error lines, the last of them, each cut short,
/// with what may be the home's data masked as «…»: numbers, quoted text, keys and long tokens. What broke stays
/// readable («поле price пустое», `'price' of undefined`, `backend.js:42`); the sums, dates and names do not leave.
fn builder_journal(
    lines: Vec<crate::plugins::controller::JournalLine>,
) -> Vec<crate::plugins::controller::JournalLine> {
    let errors: Vec<_> = lines.into_iter().filter(|line| line.level == "error").collect();
    let skip = errors.len().saturating_sub(BUILDER_JOURNAL_LINES);
    errors
        .into_iter()
        .skip(skip)
        .map(|mut line| {
            let short: String = line.message.chars().take(BUILDER_JOURNAL_CHARS).collect();
            let cut = short.len() < line.message.len();
            line.message = masked(&short);
            if cut {
                line.message.push('…');
            }
            line
        })
        .collect()
}

/// A text with what may be data or a secret masked as «…»:
/// - text in «» or "" quotes (single quotes stay: the engine names fields and code in them);
/// - numbers, with the spaces, dots, commas, colons and slashes inside them («12 400», «07.12», «10:30»), except a place
///   in the code (`backend.js:42:7`, `line 42`, `строка 42`);
/// - a DuoWave key (`vgw_…`) and any run of 32 or more of the characters keys and tokens are made of.
fn masked(text: &str) -> String {
    static QUOTED: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| regex::Regex::new(r#"«[^»]*»|"[^"]*""#).expect("a valid pattern"));
    static TOKEN: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"[A-Za-z0-9+/_-]*vgw_[A-Za-z0-9+/_-]*|[A-Za-z0-9+/_-]{32,}").expect("a valid pattern")
    });
    static NUMBER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"(\.js:|\bline |\bстрока )?\d+(?:[ .,:/]\d+)*").expect("a valid pattern")
    });
    let text = QUOTED.replace_all(text, |found: &regex::Captures| {
        let quote = &found[0];
        let (open, close) = if quote.starts_with('«') { ("«", "»") } else { ("\"", "\"") };
        format!("{open}…{close}")
    });
    let text = TOKEN.replace_all(&text, "…");
    NUMBER
        .replace_all(&text, |found: &regex::Captures| match found.get(1) {
            // A place in the code: kept, numbers and all.
            Some(_) => found[0].to_string(),
            None => "…".to_string(),
        })
        .into_owned()
}

/// The draft's history as the agent reads it: a line a record.
fn history_text(workshop: &Workshop, draft: &str) -> Result<String, String> {
    let history = workshop.history().ok_or("истории здесь нет")?;
    let feed = history.feed(draft, None, 40);
    if feed.records.is_empty() {
        return Ok("Истории у черновика ещё нет.".into());
    }
    let lines: Vec<String> = feed
        .records
        .iter()
        .map(|view| {
            let record = &view.record;
            let mut line = format!(
                "{} {} {:?} ({:?})",
                view.short,
                crate::plugins::history::restore::local_time(&record.at),
                record.kind,
                record.by.who
            );
            if let Some(version) = &record.version {
                line.push_str(&format!(" v{version}"));
            }
            if let Some(asked) = &record.asked {
                line.push_str(&format!(" просили: «{asked}»"));
            }
            if let Some(note) = &record.note {
                line.push_str(&format!(" — {note}"));
            }
            if !view.marks.is_empty() {
                line.push_str(&format!(" [{}]", view.marks.join(", ")));
            }
            line
        })
        .collect();
    Ok(text_of(&lines))
}

fn show_version(workshop: &Workshop, draft: &str, record: &str, path: Option<&str>) -> Result<String, String> {
    let history = workshop.history().ok_or("истории здесь нет")?;
    let id = history.resolve(draft, record).ok_or("такой записи нет")?;
    let found = history.record(&id).ok_or("такой записи нет")?;
    match path {
        Some(path) => {
            let bytes = history.file_at(&found.tree, path).ok_or_else(|| format!("в той записи нет {path}"))?;
            String::from_utf8(bytes).map_err(|_| "файл не текстовый".to_string())
        }
        None => Ok(text_of(&serde_json::json!({ "record": found, "files": history.files_of(&id) }))),
    }
}

fn compare_text(workshop: &Workshop, draft: &str, from: &str, to: Option<&str>) -> Result<String, String> {
    let history = workshop.history().ok_or("истории здесь нет")?;
    let from = history.resolve(draft, from).ok_or("такой записи нет")?;
    let to = match to.filter(|to| !to.is_empty()) {
        Some(to) => Some(history.resolve(draft, to).ok_or("такой записи нет")?),
        None => None,
    };
    history.compare(draft, Some(&from), to.as_deref()).map(|comparison| text_of(&comparison))
}

async fn merge_tool(workshop: &Workshop, draft: &str, record: &str) -> Result<String, String> {
    let history = workshop.history().ok_or("истории здесь нет")?;
    let id = history.resolve(draft, record).ok_or("такой записи нет")?;
    let by = Author { who: Who::Agent, name: None, via: None };
    let report = workshop.merge(draft, &id, false, by, None).await.map_err(|error| error.message)?;
    Ok(match report.merge {
        Some(merge) => workshop.merge_brief(&merge),
        None => report.message,
    })
}

/// The agent's instructions: the skill, the draft it works on now, the home it builds for (home.rs) and the recipe
/// picked for the request, if one was (docs/plans/widgets-apps.md, stage 3).
pub fn instructions(workshop: &Workshop, draft: &str, recipe: Option<&str>) -> String {
    let view = workshop.draft(draft);
    // Made in a project's chat: the project's folder is the app's from the start (docs/plans/widgets-apps.md, §6).
    let project = view
        .as_ref()
        .ok()
        .and_then(|view| view.project.as_deref())
        .and_then(|id| crate::talk::threads::thread(workshop.host().db(), id).ok().flatten())
        .and_then(|thread| project_line(&thread.title, thread.folder.as_deref()?))
        .unwrap_or_default();
    let now = match view {
        Ok(view) => format!(
            "The draft now: «{}» ({}), version {}, files: {}. Installed on the gateway: {}.",
            view.title.clone().unwrap_or_else(|| draft.to_string()),
            view.kind.map(|kind| kind.as_str()).unwrap_or("?"),
            view.version.clone().unwrap_or_else(|| "?".into()),
            view.files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>().join(", "),
            view.installed.clone().unwrap_or_else(|| "none".into())
        ),
        Err(_) => format!("The draft «{draft}» does not exist yet."),
    };
    let placement = workshop.host().placement_now();
    // The household's language (item 50: a widget asked for in Russian came out in English, its date American), named
    // in English (finding 29 of the hand check of 09.12): the texts people see are written in it first, the dates and
    // numbers in its format; none set — the request's.
    let household = crate::locale::household(workshop.host().settings());
    let language = match household.as_deref() {
        Some(code) => format!("The household's language is {} (`{code}`)", crate::locale::english_name(code)),
        None => "No household language is set: take the request's language".to_string(),
    };
    let card = workshop.kept_card(draft);
    let who = card.as_ref().and_then(|card| card.who.clone());
    let home = super::home::section(workshop, draft, who.as_deref());
    // The recipe and the shape «Чутьё» decided stay with the draft's card: a later run on it reads them too.
    let recipe = recipe.map(str::to_string).or_else(|| card.as_ref().and_then(|card| card.recipe.clone()));
    let shape = card.as_ref().map(shape_line).unwrap_or_default();
    let connections = connections_line(&workshop.connections());
    let skills = skills_line(workshop);
    format!(
        "{}\n\n## Now\n\n{now} The gateway runs on: {} ({}). {language}: write the title, the description and every text \
people see in it (first in `languages`), English second; dates, times and numbers through `Intl` in the household's \
language (`host.i18n.locale`, `useLocale()`), not in the American way. Answer in the language of the request, short \
and to the point: what you did, what you checked, what is next. Show code only when asked: it is in the draft.\n\n\
## The home\n\n{home}{connections}{skills}{}{shape}{project}",
        skill_text(),
        placement.title(),
        placement.as_str(),
        recipe_line(workshop, recipe.as_deref())
    )
}

/// The home's MCP connections in the builder's «Дом»: which there are, and that an app calls them over the bus. None
/// when the home has none.
fn connections_line(connections: &[BuilderConnection]) -> String {
    if connections.is_empty() {
        return String::new();
    }
    let named: Vec<String> = connections
        .iter()
        .map(|connection| {
            let closed = if connection.apps { "" } else { ", closed to apps" };
            format!("«{}» (mcp/{}{closed})", connection.title, connection.id)
        })
        .collect();
    format!(
        "\n\nThe home's connections (MCP): {}. If the request is about one of these services, the app calls it over the \
bus, `host.bus.call(\"mcp/<id>\", \"<tool>\", {{…}})`, with the permission `call:mcp/<id>`, and no `net:` to its address. \
The tools and their arguments: docs «connections».",
        named.join(", ")
    )
}

/// What the draft becomes, as «Чутьё» `shape` decided (docs/plans/widgets-apps.md, stage 3): an app's window, a
/// service's schedules and backend, a desk's widget among its set, the parts the kit lacks. Nothing for a plain widget.
fn shape_line(card: &super::meta::DraftMeta) -> String {
    let mut lines = Vec::new();
    match card.shape.as_deref() {
        Some("app") => lines.push(
            "This is an app: it has its own window, and a small card for the desk if wanted. Make a window with its own markup as the page `window.html` (data through `duowave.call`); take `panel.js` only for what the panel's SDK gives: the kit's parts, MIDI, 3D, sound.".to_string(),
        ),
        Some("service") => lines.push(
            "This is a service: it works by itself, on a schedule (`schedules` in the manifest) and in `backend.js`, with no window and no process of its own. On the desk, a card with its state: when it ran, what it found."
                .to_string(),
        ),
        _ => {}
    }
    if let Some(item) = card.set.get(card.step) {
        let others: Vec<String> = card
            .set
            .iter()
            .enumerate()
            .filter(|(step, _)| *step != card.step)
            .map(|(_, other)| format!("«{}»", other.title))
            .collect();
        lines.push(format!(
            "This is widget {} of {} of one desk: «{}» (kind: {}). Make only this one. The desk's other widgets are made apart: {}.",
            card.step + 1,
            card.set.len(),
            item.title,
            item.kind,
            others.join(", ")
        ));
    }
    if !card.missing.is_empty() {
        lines.push(format!(
            "The cards' kit has no such parts: {}. Make them yourself in a window, or build them from the parts there are.",
            card.missing.join(", ")
        ));
    }
    match lines.is_empty() {
        true => String::new(),
        false => format!("\n\n{}", lines.join(" ")),
    }
}

/// The line of a project's folder for a draft made in its chat: its bus address, and the right to ask for. Nothing for
/// a folder outside the projects' one.
fn project_line(title: &str, folder: &str) -> Option<String> {
    let name = folder.strip_prefix(crate::talk::chat::PROJECTS)?.strip_prefix('/').filter(|name| !name.is_empty())?;
    Some(format!(
        "\n\nThe request came from the project «{title}». Its folder on the bus: `files/project/{name}`. If the app needs \
its files, ask for `call:files/project/{name}/*` in the manifest."
    ))
}

/// The recipe picked for the request: the builder reads it and the principles before its first file. Nothing for a
/// name «Рецепты» do not have.
fn recipe_line(workshop: &Workshop, recipe: Option<&str>) -> String {
    let Some(id) = recipe.map(str::trim).filter(|id| Recipes::of(workshop.host()).recipe(id).is_some()) else {
        return String::new();
    };
    format!(
        "\n\nThe recipe of this request is «{id}»: read it (`docs`, topic «recipes/{id}») and the principles (`docs`, \
topic «principles») before the first file."
    )
}

/// The agent's own model (`workshop.agent`): None — the smart profile of «Мозг».
pub fn model_of(workshop: &Workshop) -> Option<BrainPick> {
    workshop.host().settings().get(&WORKSHOP_AGENT, None)
}

/// What the agent answers with: the workshop's instructions, its own model or the smart profile.
pub fn context(workshop: &Workshop, draft: &str, model: Option<BrainPick>) -> DialogContext {
    context_with(workshop, draft, model, None)
}

/// The same with the recipe picked for the request.
pub fn context_with(workshop: &Workshop, draft: &str, model: Option<BrainPick>, recipe: Option<&str>) -> DialogContext {
    DialogContext {
        profile: Some(ModelProfile::Smart),
        system: Some(instructions(workshop, draft, recipe)),
        model,
        // Its deals are the workshop's (src/router).
        seat: Some(crate::router::Seat::Workshop),
        ..DialogContext::default()
    }
}

/// One answer of the agent for a draft: phrases as the model writes them; its tool calls run on the workshop and are
/// told through `told` (name, input; then name, answer, failed).
pub fn chat(
    dialog: &Arc<DialogService>,
    workshop: Arc<Workshop>,
    key: &str,
    draft: &str,
    message: &str,
    told: Arc<dyn Fn(ChatStep) + Send + Sync>,
    cancel: CancellationToken,
) -> PhraseStream {
    let how = Work { by: By::Panel, rules: None, install: true, told: Some(told), recipe: None };
    work(dialog, workshop, key, draft, message, how, cancel)
}

/// How a run of the agent goes: who asked, the rules besides the skill (the background's), whether it may install
/// (never for a station: a voice can be faked), who hears its calls besides the activity, the recipe picked for the
/// request (stage 3's «Чутьё»; none until then).
pub struct Work {
    pub by: By,
    pub rules: Option<&'static str>,
    pub install: bool,
    pub told: Option<Arc<dyn Fn(ChatStep) + Send + Sync>>,
    pub recipe: Option<String>,
}

/// One run of the agent on a draft, its steps in the activity (the panel's plaque, the workshop's log, the draft's
/// card); «Остановить» ends it.
pub fn work(
    dialog: &Arc<DialogService>,
    workshop: Arc<Workshop>,
    key: &str,
    draft: &str,
    message: &str,
    how: Work,
    cancel: CancellationToken,
) -> PhraseStream {
    let mut context = context_with(&workshop, draft, model_of(&workshop), how.recipe.as_deref());
    // The agent's turns write files: their own, longer limit (WORKSHOP_MAX_TOKENS), not a spoken answer's.
    let max_tokens = dialog.config.workshop_max_tokens;
    context.max_tokens = Some(max_tokens);
    if let Some(rules) = how.rules {
        context.system = context.system.map(|system| format!("{system}\n\n{rules}"));
    }
    let run = workshop.activity().begin(draft, how.by, message, &cancel);
    // A model without tools writes no file a run could be judged by (echo, in tests): its check alone decides, as
    // before. With tools, a run that changed nothing is no «готово».
    if !dialog.tools_for(&context) {
        run.changed.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let draft_id = draft.to_string();
    let (tools_workshop, told_run, told) = (workshop.clone(), run.clone(), how.told);
    let offered: Vec<LlmTool> = tools(false).into_iter().filter(|tool| how.install || tool.name != "install").collect();
    let mut toolbox = ToolBox::new(offered, move |call: ToolCall, _cancel: CancellationToken| {
        let (workshop, draft, told, run) = (tools_workshop.clone(), draft_id.clone(), told.clone(), told_run.clone());
        async move {
            if let Some(told) = &told {
                told(ChatStep::Tool { name: call.name.clone(), input: call.input.clone() });
            }
            // The answer names its call: the activity pairs each answer with the call it is for.
            let asked = workshop.activity().call(&run, &call.name, &call.input);
            let (content, failed) = run_tool(&workshop, &draft, &call.name, &call.input).await;
            workshop.activity().answer(&run, asked, &call.name, &content, failed);
            if matches!(call.name.as_str(), "write_file" | "append_file" | "edit_file" | "delete_file") {
                workshop.tell(&draft, "edited");
            }
            // The run changed the draft: its end may be «готово» (a run that changed nothing is not).
            if !failed
                && matches!(
                    call.name.as_str(),
                    "write_file" | "append_file" | "edit_file" | "delete_file" | "restore_step" | "finish_merge"
                )
            {
                run.changed.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            if let Some(told) = &told {
                told(ChatStep::Result {
                    name: call.name.clone(),
                    content: content.chars().take(600).collect(),
                    failed,
                });
            }
            Ok(if failed { ToolOutcome::error(content) } else { ToolOutcome::from(content) })
        }
    });
    toolbox.rounds = Some(ROUNDS);
    toolbox.budget_ms = Some(BUDGET_MS);
    toolbox.round_ms = Some(round_ms(max_tokens));
    // DuoWave's plan says how long an answer its model gives: the agent asks that, not WORKSHOP_MAX_TOKENS (07.12).
    toolbox.up_to_cap = true;
    toolbox.cut_note = Some(cut_note);
    toolbox.cut_answer_note = Some(CUT_ANSWER);
    // A file written in parts: the pieces of one turn go in their order.
    toolbox.in_order = true;
    // Long work outlives a network that blinks: a step the connection broke (14.11, «Anthropic stream broke … Operation
    // timed out» in the middle of a game) is asked again instead of failing the whole run.
    toolbox.retries = RETRIES;
    // Forty rounds over one growing history: each pays in full only for what is new (Claude's cache).
    toolbox.cache_history = true;
    // A last round forced by the limits: the run may have stopped half-way (the card's «не доделано»).
    toolbox.limited = Some(run.limited.clone());
    // The model's thinking took its answer whole again: the card says why it is not finished.
    toolbox.thought_away = Some(run.thought.clone());
    // Words added on the way go to the agent between its steps (docs/plans/audio-interface.md, «Вдогонку»).
    let (inbox_workshop, inbox_run) = (workshop.clone(), run.clone());
    toolbox.inbox = Some(Arc::new(move || {
        let notes = inbox_workshop.activity().take_notes(&inbox_run);
        (!notes.is_empty()).then(|| format!("{AFTER}{}", notes.join("\n")))
    }));
    let answer = dialog.answer(key, message, context, run.cancel.clone(), Some(toolbox));
    workshop.activity().watch(run, answer)
}

/// What the agent did on the way, for the panel's chat.
#[derive(Debug, Clone)]
pub enum ChatStep {
    Tool { name: String, input: Map<String, Value> },
    Result { name: String, content: String, failed: bool },
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A builder is told the home's connections: the bus call and its right, each open one's tools with their
    /// arguments, a closed one as closed. A draft that reaches a connection's host with `net:` is told to use the bus.
    #[test]
    fn a_builder_is_told_the_connections_and_warned_off_their_hosts() {
        use crate::mcp::mcp_service::{BuilderConnection, BuilderTool};
        let wiki = BuilderConnection {
            id: "wiki".into(),
            title: "DeepWiki".into(),
            host: Some("mcp.deepwiki.com".into()),
            apps: true,
            admin_only: false,
            tools: vec![BuilderTool {
                name: "ask_question".into(),
                about: "Ask any question\n about a repository.".into(),
                input: serde_json::json!({ "type": "object", "properties": { "repoName": { "type": "string" } } }),
            }],
        };
        let closed = BuilderConnection {
            id: "mail".into(),
            title: "Почта".into(),
            host: Some("mail.example".into()),
            apps: false,
            admin_only: true,
            tools: Vec::new(),
        };
        let doc = connections_doc(&[wiki.clone(), closed.clone()]);
        assert!(doc.contains("host.bus.call(\"mcp/<id>\""), "{doc}");
        assert!(doc.contains("## mcp/wiki — DeepWiki, mcp.deepwiki.com"), "{doc}");
        assert!(doc.contains("- ask_question: Ask any question about a repository."), "{doc}");
        assert!(doc.contains(r#""repoName""#), "{doc}");
        assert!(doc.contains("## mcp/mail — Почта, mail.example, admins only\nClosed to apps"), "{doc}");
        assert!(connections_doc(&[]).contains("no connections"));

        let hosts = ["Mcp.DeepWiki.com".to_string(), "api.example".to_string(), "mail.example".to_string()];
        let warnings = connection_warnings(&hosts, &[wiki, closed]);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].contains("«DeepWiki»") && warnings[0].contains("call:mcp/wiki"), "{warnings:?}");
        assert!(warnings[1].contains("call:mcp/mail"), "{warnings:?}");
    }

    /// A builder reads only the journal's error lines, the last of them, short, with the home's data masked and what
    /// broke kept.
    #[test]
    fn a_builder_reads_the_journal_masked() {
        let line = |level: &str, message: String| crate::plugins::controller::JournalLine {
            at: "t".into(),
            level: level.into(),
            message,
        };
        let token = "A".repeat(40);
        let mut lines: Vec<_> = (0..60).map(|n| line("error", format!("сбой номер {n}"))).collect();
        lines.push(line("info", "выручка 12 400 ₽ за 07.12".into()));
        lines.push(line("call", "today (кнопка): готово".into()));
        lines.push(line("error", format!("key vgw_abc123_def and {token}, short ok-token")));
        lines.push(line("error", "касса вернула 12 400 ₽ за 07.12, смена «Кассир», поле price пустое".into()));
        lines.push(line(
            "error",
            r#"TypeError: cannot read 'price' of undefined at backend.js:42:7 {"name":"Бариста"}"#.into(),
        ));
        lines.push(line("error", "я".repeat(300)));
        let read = builder_journal(lines);
        assert_eq!(read.len(), 50, "only error lines, the last 50");
        assert!(read.iter().all(|line| line.level == "error"));
        assert_eq!(read[0].message, "сбой номер …");
        assert_eq!(read[46].message, "key … and …, short ok-token");
        assert_eq!(read[47].message, "касса вернула … ₽ за …, смена «…», поле price пустое");
        assert_eq!(read[48].message, r#"TypeError: cannot read 'price' of undefined at backend.js:42:7 {"…":"…"}"#);
        assert_eq!(read[49].message.chars().count(), 201, "cut to 200 with «…»");
        assert_eq!(masked("line 12 and строка 7 stay, 3 goes"), "line 12 and строка 7 stay, … goes");
        assert_eq!(builder_tools(true).len() + OWNER_ONLY.len(), tools(true).len());
    }

    /// docs/plans/widgets-apps.md, §6: a draft made in a project's chat is told the project's folder and the right to
    /// ask for it.
    #[test]
    fn a_project_s_draft_is_told_its_folder() {
        let line = project_line("Кофейня", "Projects/Кофейня").expect("a line");
        assert!(line.contains("`files/project/Кофейня`") && line.contains("`call:files/project/Кофейня/*`"), "{line}");
        assert_eq!(project_line("Кофейня", "Elsewhere/Кофейня"), None);
        assert_eq!(project_line("Кофейня", "Projects/"), None);
    }

    /// «Рецепты» are topics of `docs`: the principles and each recipe by its id. Their examples join the list, each
    /// with what it shows, and give their files; a name that is none lists them all again.
    #[test]
    fn the_docs_tool_serves_the_recipes_principles_and_examples() {
        let recipes = Recipes::built_in();
        let topics = docs_topics();
        assert!(topics.iter().any(|topic| topic == "principles") && topics.iter().any(|topic| topic == "examples"));
        for id in recipes.ids() {
            assert!(topics.contains(&format!("recipes/{id}")), "{id}");
            assert_eq!(Some(recipe_doc(&recipes, &id)), recipes.recipe(&id));
            assert!(docs_description().contains(&id), "{id}");
        }
        if !recipes.ids().is_empty() {
            assert!(recipe_doc(&recipes, "no-such").starts_with("Рецепта «no-such» нет. Есть: «recipes/"));
            assert!(recipe_doc(&recipes, "").starts_with("Рецепты: «recipes/"));
        }
        let list = examples_doc("");
        for name in recipes.examples() {
            assert!(list.contains(&format!("`{name}` — из «Рецептов»: «")), "{name} in the list:\n{list}");
            let doc = examples_doc(&name);
            assert!(
                doc.starts_with(&format!("# Пример «{name}» из «Рецептов»")) && doc.contains("## manifest.json"),
                "{name}"
            );
        }
        assert_eq!(examples_doc("no-such"), list);
        assert!(examples_doc("weather").contains("## backend.js"), "a built-in example's name wins");
        assert!(!list.contains("Вид — свой"), "no look is written into the rules");
    }
}
