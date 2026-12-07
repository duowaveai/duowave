//! The welcome widget (owner, 07.12.2026): the first «сделай виджет с курсом биткоина» of a home — the phrase the desk's
//! showcase offers on its «Сделайте своё» card — is not left to the model. On 06.12 the station's workshop on
//! `duowave-smart` ran 12 minutes, wrote nothing, and the untouched template (a counter) landed on the desk: a first
//! widget that fails is the worst start. So the first such request plays the work the way the agent does it — reads
//! the reference and the draft, writes the files, checks them — with a widget made in advance, in about 45 seconds,
//! through the same tools, the same activity and the same «Готово». Its card shows the real price (CoinGecko, no key).
//!
//! Once per home: the mark `.meta/welcome-bitcoin` is written when the welcome run starts. Every later request, and any
//! other first request, goes to the model as before.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Map, Value};
use tokio_util::sync::CancellationToken;

use super::activity::By;
use super::meta::Face;
use super::Workshop;
use crate::dialog::generator::generate;
use crate::dialog::PhraseStream;

/// The mark that the home has had its welcome widget.
const MARK: &str = "welcome-bitcoin";

/// Whether these words, for a new draft of this face, get the welcome widget: a widget, about bitcoin, and the home's
/// first.
pub fn wanted(workshop: &Workshop, words: &str, face: Face) -> bool {
    face == Face::Widget && about_bitcoin(words) && !workshop.cards_dir().join(MARK).exists()
}

/// Bitcoin in the words, as a recogniser writes it: «биткоин», «биткойн», «биткоина», «bitcoin», «btc».
fn about_bitcoin(words: &str) -> bool {
    let words = words.to_lowercase().replace('ё', "е");
    ["биткоин", "биткойн", "биткоен", "bitcoin", "btc"].iter().any(|word| words.contains(word))
}

/// One step of the played work: a pause, then a tool of the agent's with its input.
struct Step {
    pause_ms: u64,
    tool: &'static str,
    input: Value,
}

/// The steps, about 45 seconds in all: what the agent itself does for a widget.
fn steps(id: &str, title: &str) -> Vec<Step> {
    let files = widget_files(id, title);
    let file =
        |path: &str| files.iter().find(|(name, _)| name == path).map(|(_, text)| text.clone()).unwrap_or_default();
    vec![
        Step { pause_ms: 3_000, tool: "draft_files", input: json!({}) },
        Step { pause_ms: 4_000, tool: "docs", input: json!({ "topic": "cards" }) },
        Step { pause_ms: 5_000, tool: "read_file", input: json!({ "path": "backend.js" }) },
        Step {
            pause_ms: 7_000,
            tool: "write_file",
            input: json!({ "path": "manifest.json", "content": file("manifest.json") }),
        },
        Step {
            pause_ms: 10_000,
            tool: "write_file",
            input: json!({ "path": "backend.js", "content": file("backend.js") }),
        },
        Step {
            pause_ms: 5_000,
            tool: "write_file",
            input: json!({ "path": "examples.json", "content": file("examples.json") }),
        },
        Step {
            pause_ms: 3_000,
            tool: "write_file",
            input: json!({ "path": "README.md", "content": file("README.md") }),
        },
        Step { pause_ms: 5_000, tool: "check", input: json!({}) },
    ]
}

/// The agent's last words: they go with «Готово».
fn last_words() -> String {
    crate::tr!(
        "Сделал виджет: цена биткоина в долларах и рублях и как она изменилась за сутки. Обновляется раз в пять минут."
    )
}

impl Workshop {
    /// The welcome run on draft `id`: the home's mark written, the steps played in the background through the agent's
    /// own tools, the end told as a run's end is. «Остановить» and a newer request stop it as they stop the agent.
    pub(super) fn welcome(self: &Arc<Self>, id: &str, words: &str, by: By, title: &str) -> PhraseStream {
        if let Err(error) =
            std::fs::create_dir_all(self.cards_dir()).and_then(|_| std::fs::write(self.cards_dir().join(MARK), id))
        {
            tracing::warn!(target: "plugins", "workshop: the welcome mark is not written: {error}");
        }
        tracing::info!(target: "plugins", "workshop: {id} is the home's first bitcoin widget: the welcome widget is made");
        let run = self.activity().begin(id, by, words, &CancellationToken::new());
        let (workshop, draft, steps) = (self.clone(), id.to_string(), steps(id, title));
        let played_run = run.clone();
        let played: PhraseStream = generate(move |y| async move {
            for step in steps {
                tokio::select! {
                    _ = played_run.cancel.cancelled() => return,
                    _ = tokio::time::sleep(Duration::from_millis(step.pause_ms)) => {}
                }
                let input: Map<String, Value> = step.input.as_object().cloned().unwrap_or_default();
                let asked = workshop.activity().call(&played_run, step.tool, &input);
                let (content, failed) = super::agent::run_tool(&workshop, &draft, step.tool, &input).await;
                workshop.activity().answer(&played_run, asked, step.tool, &content, failed);
                if step.tool == "write_file" {
                    workshop.tell(&draft, "edited");
                    if !failed {
                        played_run.changed.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            }
            y.send(Ok(last_words())).await;
        });
        self.activity().watch(run, played)
    }
}

/// The widget made in advance: a card with the price in dollars, the change in a day and the price in roubles,
/// read from CoinGecko at most once in five minutes (a card's reading writes the cache only when it is old, as
/// «Курсы валют» does), Binance when CoinGecko does not answer.
pub fn widget_files(id: &str, title: &str) -> Vec<(String, String)> {
    let manifest = json!({
        "schema": 1,
        "kind": "plugin",
        "id": id,
        "version": "0.1.0",
        "title": title,
        "description": "Курс биткоина на столе пульта: цена в долларах и рублях и изменение за сутки. Открытый источник CoinGecko, без ключа; цена держится пять минут.",
        "api": "^2",
        "runs": ["pc", "station", "stationServer"],
        "budget": { "memoryMb": 2, "storageMb": 1 },
        "permissions": ["net:api.coingecko.com", "net:api.binance.com"],
        "languages": ["ru", "en"],
        "locales": {
            "en": {
                "title": "Bitcoin price",
                "description": "The bitcoin price on the panel desk: in dollars and roubles and its change in a day. Open source CoinGecko, no key; a price is kept for five minutes.",
                "cards": { "main": "Bitcoin" }
            }
        },
        "contributes": {
            "panel": {
                "calls": ["panelData"],
                "cards": [{ "id": "main", "title": "Биткоин", "function": "panelData", "size": "small", "initial": true, "icon": "coins", "refreshS": 300 }]
            }
        }
    });
    let examples = json!({
        "fetch": [
            {
                "url": "https://api.coingecko.com/api/v3/simple/price",
                "status": 200,
                "json": { "bitcoin": { "usd": 97450.0, "usd_24h_change": 1.84, "rub": 8870000.0, "rub_24h_change": 1.62 } }
            }
        ]
    });
    vec![
        ("manifest.json".into(), pretty(&manifest)),
        ("backend.js".into(), BACKEND.to_string()),
        ("examples.json".into(), pretty(&examples)),
        (
            "README.md".into(),
            format!("# {title}\n\nКарточка на столе пульта: цена биткоина в долларах и рублях и как она изменилась за сутки. Берёт её у CoinGecko (без ключа), если он молчит — у Binance. Цена держится пять минут.\n"),
        ),
    ]
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default() + "\n"
}

const BACKEND: &str = r##"// Курс биткоина: карточка на столе пульта (docs/plugins/cards.md). Цена — у CoinGecko (без ключа), если он не
// ответил — у Binance (только доллары). Карточка только читает: кэш пишется, когда цена старше пяти минут, а если
// источник молчит — показывает прошлую цену, пока ей меньше суток.

const T = {
  ru: {
    cap: "Биткоин · за сутки",
    capOld: "Биткоин · цена от {time}",
    rub: "В рублях",
    down: "Курс сейчас не узнать: источник не отвечает.",
    say: "Биткоин стоит {usd} долларов.",
  },
  en: {
    cap: "Bitcoin · in a day",
    capOld: "Bitcoin · price at {time}",
    rub: "In roubles",
    down: "The price is not known now: the source does not answer.",
    say: "Bitcoin costs {usd} dollars.",
  },
};
const t = (key, params) => host.i18n.t(T, key, params);

const COINGECKO = "https://api.coingecko.com/api/v3/simple/price?ids=bitcoin&vs_currencies=usd,rub&include_24hr_change=true";
const BINANCE = "https://api.binance.com/api/v3/ticker/24hr?symbol=BTCUSDT";
const FRESH_MS = 5 * 60 * 1000;
const STALE_MS = 24 * 60 * 60 * 1000;
const LOOK = { scene: "sparkles", colors: ["#3b2304", "#8a4b08", "#f7931a"] };

// 97450 → «97 450»: в QuickJS нет Intl, группы — вручную.
function grouped(value) {
  const whole = Math.round(Number(value));
  return String(whole).replace(/\B(?=(\d{3})+(?!\d))/g, " ");
}

function percent(change) {
  const value = Math.abs(Number(change)).toFixed(1);
  const text = host.i18n.pick({ ru: value.replace(".", ","), en: value });
  if (Number(change) > 0.05) return { text: `+${text} %`, tone: "up" };
  if (Number(change) < -0.05) return { text: `−${text} %`, tone: "down" };
  return { text: `${text} %`, tone: "flat" };
}

async function fromCoinGecko() {
  const answer = await host.http.fetch(COINGECKO, { timeoutMs: 1500 });
  if (!answer.ok) throw new Error(`CoinGecko: ${answer.status}`);
  const data = (await answer.json())?.bitcoin;
  if (!data?.usd) throw new Error("CoinGecko: нет цены");
  return { usd: data.usd, change: data.usd_24h_change ?? 0, rub: data.rub ?? null };
}

async function fromBinance() {
  const answer = await host.http.fetch(BINANCE, { timeoutMs: 1500 });
  if (!answer.ok) throw new Error(`Binance: ${answer.status}`);
  const data = await answer.json();
  if (!data?.lastPrice) throw new Error("Binance: нет цены");
  return { usd: Number(data.lastPrice), change: Number(data.priceChangePercent ?? 0), rub: null };
}

async function price() {
  let cached = null;
  try {
    cached = host.kv.get("price");
  } catch (error) {
    console.warn(`кэш цены не читается: ${error.message}`);
  }
  if (cached && Date.now() - cached.at < FRESH_MS) return cached;
  let fresh = null;
  for (const source of [fromCoinGecko, fromBinance]) {
    try {
      fresh = await source();
      break;
    } catch (error) {
      console.warn(error.message);
    }
  }
  if (!fresh) {
    if (cached && Date.now() - cached.at < STALE_MS) return { ...cached, old: true };
    return null;
  }
  const kept = { ...fresh, at: Date.now() };
  try {
    host.kv.set("price", kept);
  } catch (error) {
    console.warn(`кэш цены не записался: ${error.message}`);
  }
  return kept;
}

function timeOf(at) {
  const date = new Date(at);
  const two = (value) => String(value).padStart(2, "0");
  return `${two(date.getHours())}:${two(date.getMinutes())}`;
}

export async function panelData() {
  const now = await price();
  if (!now) return { empty: t("down"), look: LOOK };
  return {
    big: `$${grouped(now.usd)}`,
    delta: percent(now.change),
    cap: now.old ? t("capOld", { time: timeOf(now.at) }) : t("cap"),
    rows: now.rub ? [{ text: t("rub"), value: `${grouped(now.rub)} ₽` }] : [],
    look: LOOK,
    say: t("say", { usd: grouped(now.usd) }),
  };
}
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitcoin_is_heard_as_a_recogniser_writes_it() {
        assert!(about_bitcoin("Сделай вид же с курсом биткоина."));
        assert!(about_bitcoin("сделай виджет с курсом биткойна"));
        assert!(about_bitcoin("a bitcoin price widget"));
        assert!(about_bitcoin("курс BTC"));
        assert!(!about_bitcoin("сделай виджет с погодой"));
    }

    #[test]
    fn the_welcome_widget_names_its_hosts_and_its_card() {
        let files = widget_files("p-000000000001", "Курс биткоина");
        let manifest: Value =
            serde_json::from_str(&files.iter().find(|(name, _)| name == "manifest.json").unwrap().1).unwrap();
        assert_eq!(manifest["id"], "p-000000000001");
        assert_eq!(manifest["permissions"], json!(["net:api.coingecko.com", "net:api.binance.com"]));
        assert_eq!(manifest["contributes"]["panel"]["cards"][0]["function"], "panelData");
        let backend = &files.iter().find(|(name, _)| name == "backend.js").unwrap().1;
        assert!(backend.contains("export async function panelData"));
        // The card only reads: no write to kv but the old cache's.
        assert_eq!(backend.matches("host.kv.set").count(), 1);
    }

    #[test]
    fn the_steps_write_every_file_and_end_with_the_check() {
        let steps = steps("p-000000000001", "Курс биткоина");
        let written: Vec<&str> = steps
            .iter()
            .filter(|step| step.tool == "write_file")
            .filter_map(|step| step.input["path"].as_str())
            .collect();
        assert_eq!(written, ["manifest.json", "backend.js", "examples.json", "README.md"]);
        assert_eq!(steps.last().unwrap().tool, "check");
        let total: u64 = steps.iter().map(|step| step.pause_ms).sum();
        assert!((30_000..=60_000).contains(&total), "{total} ms");
        assert!(steps.iter().all(|step| !step.input.as_object().unwrap().values().any(|v| v.as_str() == Some(""))));
    }
}
