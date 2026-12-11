//! What a person, a key or a voice may do. Two families: the panel's and the API's actions (`station.mode`,
//! `models.manage`, …) and the use of Alice's capabilities by voice or by the model's tools (`use:music`). A grant
//! may end in `*`: `*` is everything, `use:*` every capability. Pure data: the panel, the HTTP checks, the router
//! and the model's tools read the same catalog.

use crate::core::capabilities::{CapabilityName, CAPABILITY_NAMES};

/// The panel's and the API's permissions, with their titles for people.
pub const PERMISSIONS: &[(&str, &str)] = &[
    ("station.view", "Смотреть колонку: состояние, сессии, маршруты, модели, характер"),
    ("station.say", "Говорить через колонку"),
    ("station.mode", "Переключать режим: Алиса, Алиса + ваш ИИ, Ваш ИИ"),
    ("routes.edit", "Менять маршруты возможностей"),
    ("models.manage", "Скачивать, удалять и выбирать голоса и распознавание, перезапускать их серверы"),
    ("persona.edit", "Менять характер"),
    ("journal.view", "Читать журнал запросов: что говорили колонке"),
    ("users.manage", "Добавлять людей, менять их роли, права и ключи доступа"),
    ("stations.manage", "Подключать колонки, давать им имена, отключать чужие"),
    ("connectors.view", "Смотреть подключения"),
    ("connectors.manage", "Подключать и настраивать подключения"),
    ("mcp.use", "Пользоваться инструментами MCP-серверов: голосом и в проверочном чате"),
    ("plugins.manage", "Включать, выключать и перезагружать приложения, менять их настройки"),
    (
        "plugins.mcp",
        "Звать инструменты включённых приложений как MCP-сервер DuoWave: так их берут Claude Code и другие агенты",
    ),
    ("settings.edit", "Общие настройки"),
    ("audit.view", "Смотреть, кто что менял"),
    ("memory.view", "Смотреть память: что помнят персонажи о доме"),
    ("memory.manage", "Менять память: править и стирать записи, включать и выключать её"),
    ("system.update", "Ставить обновления DuoWave"),
    (
        "home.models",
        "Пользоваться моделями этого компьютера — распознаванием, голосом, моделью: так хаб на колонке берёт их у домашнего сервера",
    ),
    // The home line `/mcp/home` (docs/plans/own-agent.md, stage 1): what an agent's key may do in the home.
    ("agent.say", "Агенту: говорить вслух через колонку"),
    ("agent.ask", "Агенту: спрашивать «да или нет» голосом"),
    ("agent.notify", "Агенту: писать на телефон"),
    ("agent.desk", "Агенту: показывать свои дела в «Работах»"),
    // The model door `/agent/v1` (docs/plans/own-agent/home-agent.md, stage 1): the agent thinks with «Мышление»'s
    // model, and DuoWave puts its own key on the request.
    ("agent.model", "Агенту: пользоваться моделью дома"),
    // Outside MCP servers through DuoWave (docs/plans/own-agent/result-cards.md, stage 7): the servers the person
    // allowed with «Агенту можно», called by DuoWave with its own keys.
    ("agent.servers", "Агенту: пользоваться серверами из «Подключений»"),
    // Always-on (docs/plans/always-on.md, sections 4 and 9): the agent's own timers and watches, and the home's memory
    // with the key's own view.
    ("agent.timers", "Агенту: ставить себе напоминания и следить за чем-то по расписанию"),
    ("agent.memory", "Агенту: читать и пополнять память дома"),
    // The Workshop's bench `/mcp/workshop` for a builder (docs/plans/widgets-apps.md, §10): it writes and checks drafts,
    // the install stays the owner's.
    ("agent.build", "Агенту: строить приложения в Мастерской, без установки"),
    // The reverse interface (docs/plans/agent-first.md, §7): the home's tools shared by the face and every agent.
    ("agent.home", "Агенту: читать короткую картину дома"),
    ("agent.apps", "Агенту: смотреть приложения и звать их функции"),
    ("agent.screen", "Агенту: открывать и закрывать окна и места на экранах"),
    ("agent.works", "Агенту: смотреть и вести работы дома"),
    ("agent.threads", "Агенту: читать чаты и заводить проекты"),
    ("agent.search", "Агенту: искать по дому"),
    ("agent.skills", "Агенту: читать и сохранять навыки"),
];

pub const STATION_VIEW: &str = "station.view";
pub const STATION_SAY: &str = "station.say";
pub const STATION_MODE: &str = "station.mode";
pub const ROUTES_EDIT: &str = "routes.edit";
pub const MODELS_MANAGE: &str = "models.manage";
pub const PERSONA_EDIT: &str = "persona.edit";
pub const JOURNAL_VIEW: &str = "journal.view";
pub const USERS_MANAGE: &str = "users.manage";
pub const STATIONS_MANAGE: &str = "stations.manage";
pub const CONNECTORS_VIEW: &str = "connectors.view";
pub const CONNECTORS_MANAGE: &str = "connectors.manage";
pub const MCP_USE: &str = "mcp.use";
pub const PLUGINS_MANAGE: &str = "plugins.manage";
pub const PLUGINS_MCP: &str = "plugins.mcp";
pub const SETTINGS_EDIT: &str = "settings.edit";
pub const AUDIT_VIEW: &str = "audit.view";
pub const MEMORY_VIEW: &str = "memory.view";
pub const MEMORY_MANAGE: &str = "memory.manage";
pub const SYSTEM_UPDATE: &str = "system.update";
pub const HOME_MODELS: &str = "home.models";
pub const AGENT_SAY: &str = "agent.say";
pub const AGENT_ASK: &str = "agent.ask";
pub const AGENT_NOTIFY: &str = "agent.notify";
pub const AGENT_DESK: &str = "agent.desk";
pub const AGENT_MODEL: &str = "agent.model";
pub const AGENT_SERVERS: &str = "agent.servers";
pub const AGENT_TIMERS: &str = "agent.timers";
pub const AGENT_MEMORY: &str = "agent.memory";
pub const AGENT_BUILD: &str = "agent.build";
pub const AGENT_HOME: &str = "agent.home";
pub const AGENT_APPS: &str = "agent.apps";
pub const AGENT_SCREEN: &str = "agent.screen";
pub const AGENT_WORKS: &str = "agent.works";
pub const AGENT_THREADS: &str = "agent.threads";
pub const AGENT_SEARCH: &str = "agent.search";
pub const AGENT_SKILLS: &str = "agent.skills";

/// The use of a capability: by voice through the router, or as the model's tool.
pub fn use_of(capability: CapabilityName) -> String {
    format!("use:{}", capability.as_str())
}

pub fn is_panel_permission(value: &str) -> bool {
    PERMISSIONS.iter().any(|(name, _)| *name == value)
}

/// The title of a panel permission, for people; the permission itself when it has none.
pub fn title_of(permission: &str) -> String {
    PERMISSIONS
        .iter()
        .find(|(name, _)| *name == permission)
        .map(|(_, title)| crate::core::tx(title))
        .unwrap_or_else(|| permission.to_string())
}

/// Whether a string is a grant the catalog knows: a permission, `*`, `use:*`, `<group>.*` or `use:<capability>`.
pub fn is_grant(value: &str) -> bool {
    if value == "*" || value == "use:*" || is_panel_permission(value) {
        return true;
    }
    if let Some(capability) = value.strip_prefix("use:") {
        return CAPABILITY_NAMES.iter().any(|name| name.as_str() == capability);
    }
    if let Some(group) = value.strip_suffix('*') {
        return value.ends_with(".*") && PERMISSIONS.iter().any(|(name, _)| name.starts_with(group));
    }
    false
}

/// Whether a grant covers a permission: equal, or a `*` pattern over it.
pub fn covers(grant: &str, permission: &str) -> bool {
    if grant == permission || grant == "*" {
        return true;
    }
    grant.strip_suffix('*').is_some_and(|prefix| permission.starts_with(prefix))
}

/// Every permission, for the panel's lists: the panel's own first, then the capabilities.
pub fn all_permissions() -> Vec<String> {
    PERMISSIONS
        .iter()
        .map(|(name, _)| name.to_string())
        .chain(CAPABILITY_NAMES.iter().map(|name| use_of(*name)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grants_and_patterns() {
        assert!(is_grant("*"));
        assert!(is_grant("use:*"));
        assert!(is_grant("use:music"));
        assert!(!is_grant("use:flying"));
        assert!(is_grant("station.*"));
        assert!(!is_grant("nothing.*"));
        assert!(!is_grant("station.fly"));
        assert!(covers("*", "users.manage"));
        assert!(covers("use:*", "use:music"));
        assert!(covers("station.*", "station.say"));
        assert!(!covers("station.*", "stations.manage"));
        assert!(!covers("use:music", "use:radio"));
        assert!(is_grant(AGENT_MODEL) && is_grant("agent.*"));
        assert!(covers("agent.*", AGENT_MODEL));
        assert!(is_grant(AGENT_BUILD) && covers("agent.*", AGENT_BUILD) && covers("*", AGENT_BUILD));
    }
}
