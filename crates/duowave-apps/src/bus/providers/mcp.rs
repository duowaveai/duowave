//! The home's MCP connections on the bus (`mcp/…`, docs/plans/widgets-apps.md, §7). An app with `call:mcp/<id>` calls
//! any tool of that connection at `mcp/<id>`; one with `call:mcp/<id>/<tool>` calls that one tool at
//! `mcp/<id>/<tool>`. The handle is the tool's name at both addresses. Only a connection whose admin turned on
//! «Приложениям можно» is here, with the tools that are on.
//!
//! - DuoWave calls the server with its own keys: the app never sees them.
//! - The person is asked the first time, like for any right (the bus's rule).
//! - A connection for admins only is open to a chain an admin started, or to an app on its own; such an app's widgets
//!   are then for admins only (plugins/audience.rs).
//! - A tool that removes, reaches outside or costs money is dangerous: a person at the start of the chain, or their
//!   «да» for this one call.
//! - Every call is a line of the bus's journal and a `bus.call` event: who called whom and how it ended, never the
//!   content.
use std::sync::{Arc, Weak};

use futures::future::BoxFuture;
use serde_json::{Map, Value};

use crate::bus::address::{self, Address};
use crate::bus::provider::{BusError, Handle, Letter, Participant, Provider};
use crate::bus::Level;
use crate::core::identity::permissions::{use_of, MCP_USE};
use crate::core::identity::Role;
use crate::mcp::mcp_service::{AppServer, AppTool};
use crate::mcp::McpService;

/// The kind of address: `mcp/<connection id>`, `mcp/<connection id>/<tool>`.
pub const KIND: &str = "mcp";

/// The servers apps may call, as the bus sees them.
pub trait AppServers: Send + Sync {
    fn servers(&self) -> Vec<AppServer>;
    fn call(
        &self,
        server: &str,
        tool: &str,
        arguments: Map<String, Value>,
        cancel: tokio_util::sync::CancellationToken,
    ) -> BoxFuture<'static, Result<Value, String>>;
}

/// The MCP service behind the bus, held weakly: the gateway owns it.
struct Service(Weak<McpService>);

impl AppServers for Service {
    fn servers(&self) -> Vec<AppServer> {
        self.0.upgrade().map(|mcp| mcp.for_apps()).unwrap_or_default()
    }

    fn call(
        &self,
        server: &str,
        tool: &str,
        arguments: Map<String, Value>,
        cancel: tokio_util::sync::CancellationToken,
    ) -> BoxFuture<'static, Result<Value, String>> {
        let mcp = self.0.upgrade();
        let (server, tool) = (server.to_string(), tool.to_string());
        Box::pin(async move {
            let mcp = mcp.ok_or_else(|| crate::tr!("Подключения остановлены."))?;
            mcp.app_call(&server, &tool, arguments, &cancel).await
        })
    }
}

pub struct Mcp {
    servers: Arc<dyn AppServers>,
}

impl Mcp {
    pub fn new(mcp: &Arc<McpService>) -> Mcp {
        Mcp { servers: Arc::new(Service(Arc::downgrade(mcp))) }
    }

    /// Over any servers (the tests).
    pub fn over(servers: Arc<dyn AppServers>) -> Mcp {
        Mcp { servers }
    }

    /// The server and, for `mcp/<id>/<tool>`, its tool an address names.
    fn named(&self, address: &Address) -> Option<(AppServer, Option<AppTool>)> {
        if address.kind() != KIND {
            return None;
        }
        let parts: Vec<&str> = address.segments().collect();
        let server = self.servers.servers().into_iter().find(|server| Some(&server.id.as_str()) == parts.first())?;
        match parts.as_slice() {
            [_] => Some((server, None)),
            [_, tool] => {
                let tool = server.tools.iter().find(|known| known.name == *tool).cloned()?;
                Some((server, Some(tool)))
            }
            _ => None,
        }
    }
}

/// A tool as a handle: a call, its danger, the person's right a person's chain needs, admins only when the
/// connection is.
fn handle_of(server: &AppServer, tool: &AppTool) -> Handle {
    let needs = server.capability.map(use_of).unwrap_or_else(|| MCP_USE.to_string());
    Handle::new(&tool.name, Level::Call)
        .titled(&tool.title)
        .dangerous(tool.danger)
        .needs(Some(needs))
        .for_roles(server.admin_only.then(|| vec![Role::Admin]))
}

impl Provider for Mcp {
    fn kind(&self) -> &'static str {
        KIND
    }

    fn participants(&self) -> Vec<Participant> {
        self.servers
            .servers()
            .into_iter()
            .filter_map(|server| Some(Participant::new(Address::new(KIND, &server.id).ok()?, &server.title)))
            .collect()
    }

    fn participant(&self, address: &Address) -> Option<Participant> {
        let (server, tool) = self.named(address)?;
        let title = match tool {
            Some(tool) => format!("{}: {}", server.title, tool.title),
            None => server.title,
        };
        Some(Participant::new(address.clone(), &title))
    }

    fn handles(&self, address: &Address) -> Vec<Handle> {
        match self.named(address) {
            Some((server, Some(tool))) => vec![handle_of(&server, &tool)],
            Some((server, None)) => server.tools.iter().map(|tool| handle_of(&server, tool)).collect(),
            None => Vec::new(),
        }
    }

    /// The first call's question: the whole connection (`call:mcp/<id>`) or one of its tools.
    fn asking(&self, address: &Address, _handle: &str, _level: Level) -> Option<String> {
        let (server, tool) = self.named(address)?;
        Some(match tool {
            Some(tool) => crate::tr!("звать «{tool}» у подключения «{title}»", tool = tool.title, title = server.title),
            None => crate::tr!("звать подключение «{title}»", title = server.title),
        })
    }

    fn call(&self, letter: Letter) -> BoxFuture<'static, Result<Value, BusError>> {
        let servers = self.servers.clone();
        Box::pin(async move {
            if letter.from.kind() != address::APP {
                return Err(BusError::Denied(crate::tr!("Подключения дома зовут через шину только приложения.")));
            }
            let server = letter.to.name().unwrap_or_default().to_string();
            let arguments = match letter.input {
                Value::Object(arguments) => arguments,
                Value::Null => Map::new(),
                _ => return Err(BusError::Failed(crate::tr!("Данные инструмента должны быть объектом JSON."))),
            };
            servers
                .call(&server, &letter.handle, arguments, letter.trail.cancel.clone())
                .await
                .map_err(BusError::Failed)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;
    use crate::bus::danger::Danger;
    use crate::bus::{Bus, BusDeps, Trail};
    use crate::core::identity::principal::user_principal;

    /// Two connections: the café's sales for everyone, the cash book for admins; what was called, with what.
    struct Fake {
        called: Mutex<Vec<(String, String, Value)>>,
    }

    impl AppServers for Fake {
        fn servers(&self) -> Vec<AppServer> {
            let tool = |name: &str, danger: Option<Danger>| AppTool { name: name.into(), title: name.into(), danger };
            vec![
                AppServer {
                    id: "sales".into(),
                    title: "Продажи".into(),
                    admin_only: false,
                    capability: None,
                    tools: vec![tool("today", None), tool("refund", Some(Danger::Money))],
                },
                AppServer {
                    id: "cash".into(),
                    title: "Касса".into(),
                    admin_only: true,
                    capability: None,
                    tools: vec![tool("balance", None)],
                },
            ]
        }

        fn call(
            &self,
            server: &str,
            tool: &str,
            arguments: Map<String, Value>,
            _cancel: tokio_util::sync::CancellationToken,
        ) -> BoxFuture<'static, Result<Value, String>> {
            self.called.lock().unwrap().push((server.into(), tool.into(), Value::Object(arguments)));
            Box::pin(async { Ok(json!({ "content": [{ "type": "text", "text": "12 400" }], "isError": false })) })
        }
    }

    fn bus() -> (Arc<Bus>, Arc<Fake>) {
        let db = Arc::new(crate::storage::Db::memory());
        let settings =
            Arc::new(crate::settings::SettingsService::new(db.clone(), crate::core::events::EventBus::new()));
        let bus = Bus::new(BusDeps { db, settings, events: crate::core::events::EventBus::new(), keep_lines: 1000 });
        let fake = Arc::new(Fake { called: Mutex::new(Vec::new()) });
        bus.register(Arc::new(Mcp::over(fake.clone())));
        (bus, fake)
    }

    #[test]
    fn a_connection_and_each_tool_have_an_address_and_the_tool_is_the_handle() {
        let (bus, _) = bus();
        let provider = bus.provider(KIND).unwrap();
        let names = |address: &str| -> Vec<String> {
            provider.handles(&Address::parse(address).unwrap()).into_iter().map(|handle| handle.name).collect()
        };
        let listed: Vec<String> = provider.participants().into_iter().map(|p| p.address.to_string()).collect();
        assert_eq!(listed, ["mcp/sales", "mcp/cash"], "the connections, not each tool");
        assert_eq!(names("mcp/sales"), ["today", "refund"]);
        assert_eq!(names("mcp/sales/today"), ["today"]);
        assert!(names("mcp/sales/gone").is_empty() && names("mcp/other").is_empty());
        assert_eq!(bus.title_of(&Address::parse("mcp/sales/today").unwrap()), "Продажи: today");
        let refund = provider.handle(&Address::parse("mcp/sales").unwrap(), "refund").unwrap();
        assert_eq!((refund.level, refund.danger), (Level::Call, Some(Danger::Money)));
        let balance = provider.handle(&Address::parse("mcp/cash/balance").unwrap(), "balance").unwrap();
        assert_eq!(balance.roles, Some(vec![Role::Admin]), "an admins' connection is open to an admin's chain");
        // The first call's question, in people's words.
        let asking =
            |address: &str, handle: &str| provider.asking(&Address::parse(address).unwrap(), handle, Level::Call);
        assert_eq!(asking("mcp/cash", "balance").as_deref(), Some("звать подключение «Касса»"));
        assert_eq!(asking("mcp/cash/balance", "balance").as_deref(), Some("звать «balance» у подключения «Касса»"));
        assert_eq!(asking("mcp/gone", "x"), None);
    }

    /// An app with the right (its link) calls the tool through the bus; a member's chain never reaches the admins'
    /// connection; the journal keeps who called whom and the outcome, never what came back.
    #[tokio::test]
    async fn an_app_with_its_link_calls_a_tool_and_an_admins_connection_stays_closed_to_a_member() {
        use crate::bus::links::{Link, LinkSource};
        use crate::bus::Pattern;
        let (bus, fake) = bus();
        let app = Address::app("p-0123456789ab");
        for to in ["mcp/sales", "mcp/cash/balance"] {
            let link = Link::new(Pattern::exact(&app), Pattern::parse(to).unwrap(), Level::Call, LinkSource::Owner);
            bus.links.grant(link, None).unwrap();
        }
        let barista = user_principal("u-barista", "Бариста", Role::Member, None);
        let admin = user_principal("u-admin", "Администратор", Role::Admin, None);
        let sales = Address::parse("mcp/sales").unwrap();
        let answer = bus
            .call(Trail::principal(&barista), app.clone(), sales.clone(), "today", json!({ "day": "сегодня" }), vec![])
            .await
            .unwrap();
        assert_eq!(answer["content"][0]["text"], "12 400");
        let cash = Address::parse("mcp/cash/balance").unwrap();
        let closed =
            bus.call(Trail::principal(&barista), app.clone(), cash.clone(), "balance", json!({}), vec![]).await;
        assert!(matches!(closed, Err(BusError::NotFound(_))), "{closed:?}");
        bus.call(Trail::principal(&admin), app.clone(), cash, "balance", Value::Null, vec![]).await.unwrap();
        // Another tool's handle at one tool's address is not there.
        let other = bus
            .call(
                Trail::principal(&admin),
                app.clone(),
                Address::parse("mcp/sales/today").unwrap(),
                "refund",
                json!({}),
                vec![],
            )
            .await;
        assert!(matches!(other, Err(BusError::NotFound(_))), "{other:?}");
        assert_eq!(
            fake.called.lock().unwrap().clone(),
            [
                ("sales".to_string(), "today".to_string(), json!({ "day": "сегодня" })),
                ("cash".to_string(), "balance".to_string(), json!({})),
            ]
        );
        // A person's own letter is not an app's.
        let person = Address::parse("person/u-admin").unwrap();
        let refused = bus.call(Trail::principal(&admin), person, sales, "today", json!({}), vec![]).await;
        assert!(matches!(refused, Err(BusError::Denied(_))), "{refused:?}");
    }

    /// Without a link the app's first call asks the person, like any right (the app declared it).
    #[tokio::test]
    async fn without_a_link_nothing_is_called() {
        let (bus, fake) = bus();
        let app = Address::app("p-0123456789ab");
        let barista = user_principal("u-barista", "Бариста", Role::Member, None);
        let sales = Address::parse("mcp/sales").unwrap();
        let refused = bus.call(Trail::principal(&barista), app, sales, "today", json!({}), vec![]).await;
        assert!(refused.is_err(), "{refused:?}");
        assert!(fake.called.lock().unwrap().is_empty());
    }
}
