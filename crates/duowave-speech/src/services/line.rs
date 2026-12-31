//! What is common to the services that are spoken with over an open line, a WebSocket.
//!
//! - `connect`: a line is a request of the program's own HTTP client turned into a WebSocket, so DuoWave's «Выход в
//!   интернет» decides where it goes, as it does for every request.
//! - `Lines`: a service that hears a phrase while it is said (the hearing core's `line`). The service gives its address
//!   and the form of its messages (`Speaks`), the order of things is here. The line opens with the ear, before the
//!   first word. A phrase is given a tenth of a second at a time, the next one waits until the words of the one before
//!   are settled. A line that broke is opened anew with the next phrase, and an ear that hears nothing for a while has
//!   none.
//! - Such a service hears a whole recording by a line of its own: one phrase, given at once.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Result};
use duowave_hearing::heard::{Heard, LanguageBy};
use duowave_hearing::line::{Hearing, Line, Order};
use futures::future::BoxFuture;
use futures::{FutureExt, SinkExt, StreamExt};
use reqwest::header::{CONNECTION, SEC_WEBSOCKET_ACCEPT, SEC_WEBSOCKET_KEY, SEC_WEBSOCKET_VERSION, UPGRADE};
use reqwest::StatusCode;
use serde_json::Value;
use tokio::sync::oneshot;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::handshake::client::generate_key;
use tokio_tungstenite::tungstenite::handshake::derive_accept_key;
use tokio_tungstenite::tungstenite::protocol::Role;
use tokio_tungstenite::tungstenite::{Error, Message};
use tokio_tungstenite::WebSocketStream;

use super::{Hears, Recording};
use crate::audio::pcm::resample;

pub(super) type Socket = WebSocketStream<reqwest::Upgraded>;

/// How long a line may take to open.
pub(super) const OPENS_IN: Duration = Duration::from_secs(10);
/// The sound of a line: 16-bit mono at this rate.
pub(super) const RATE: u32 = 16_000;
/// How much of it goes in one message: a tenth of a second.
const AT_ONCE: usize = RATE as usize / 10;
/// A line is closed in a word, or dropped.
pub(super) const CLOSES_IN: Duration = Duration::from_secs(2);

/// How long is waited for what.
#[derive(Clone, Copy)]
struct Waits {
    /// An ear that has heard nothing for this long has no line until the next phrase: one service hangs up after 20 s
    /// and counts the time.
    speech: Duration,
    /// The phrase is over and the service tells nothing: it has stopped.
    words: Duration,
    /// The same once it has told words that will not change: these are all, though it did not say so.
    more: Duration,
    /// It has told that this is all, and some of the words may still change: they settle in no time, or never.
    last: Duration,
}

const WAITS: Waits = Waits {
    speech: Duration::from_secs(15),
    words: Duration::from_secs(10),
    more: Duration::from_millis(1500),
    last: Duration::from_millis(400),
};

/// A WebSocket from a GET request to its address, which begins with `http` here. An error never names the address: a
/// key may stand in it.
pub(super) async fn connect(request: reqwest::RequestBuilder, who: &str) -> Result<Socket> {
    let key = generate_key();
    let request = request
        .header(CONNECTION, "Upgrade")
        .header(UPGRADE, "websocket")
        .header(SEC_WEBSOCKET_VERSION, "13")
        .header(SEC_WEBSOCKET_KEY, &key);
    let opened = async {
        let answer = request.send().await.map_err(reqwest::Error::without_url)?;
        let status = answer.status();
        if status != StatusCode::SWITCHING_PROTOCOLS {
            let said: String = answer.text().await.unwrap_or_default().chars().take(200).collect();
            bail!("{who}: HTTP {} {said}", status.as_u16());
        }
        let accepted = answer.headers().get(SEC_WEBSOCKET_ACCEPT).and_then(|value| value.to_str().ok());
        if accepted != Some(derive_accept_key(key.as_bytes()).as_str()) {
            bail!("{who}: there is no WebSocket at its address");
        }
        let raw = answer.upgrade().await.map_err(reqwest::Error::without_url)?;
        Ok(WebSocketStream::from_raw_socket(raw, Role::Client, None).await)
    };
    let opened = tokio::time::timeout(OPENS_IN, opened).await;
    opened.map_err(|_| anyhow!("{who}: no connection in {} s", OPENS_IN.as_secs()))?
}

/// A service that hears by a line: its address and the form of its messages.
pub trait Speaks: Send + Sync + 'static {
    /// Its name, for errors.
    fn who(&self) -> &'static str;
    /// The request that opens a line, with the key.
    fn opens(&self, http: &reqwest::Client) -> reqwest::RequestBuilder;
    /// The first message, with the language spoken where somebody knows it.
    fn begins(&self, language: Option<&str>) -> Message;
    /// Whether it takes sound only after it has answered the first message (`Told::Ready`).
    fn answers(&self) -> bool {
        false
    }
    /// Whether the language it tells is the one it heard, even when it was told one.
    fn hears_language(&self) -> bool {
        false
    }
    /// How long one line may be used.
    fn lasts(&self) -> Duration;
    /// A phrase begins.
    fn phrase(&self) -> Option<Message> {
        None
    }
    fn sound(&self, pcm: &[i16]) -> Message;
    /// The phrase is over: its words are to be settled.
    fn over(&self) -> Vec<Message>;
    /// What a message of its means.
    fn tells(&self, message: &Value) -> Vec<Told>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Told {
    /// The line takes sound.
    Ready,
    /// Words that will not change, as they are written after the ones before, and their language.
    Settled(String, Option<String>),
    /// Words that may change, in place of the last such ones.
    Unsettled(String),
    /// All the words of the phrase are told.
    Whole,
    /// It will hang up soon.
    Leaves,
    Refused(String),
}

/// A service's lines.
pub struct Lines {
    service: Arc<dyn Speaks>,
    http: reqwest::Client,
    waits: Waits,
}

impl Lines {
    pub fn new(service: impl Speaks, http: reqwest::Client) -> Lines {
        Lines { service: Arc::new(service), http, waits: WAITS }
    }

    fn open(&self, language: Option<&str>) -> Line {
        let (line, hearing) = Line::open();
        let language = language.map(str::to_string);
        let (service, http) = (self.service.clone(), self.http.clone());
        let mut kept = Kept { service, http, waits: self.waits, language, line: None };
        tokio::spawn(async move {
            let closed = hearing.closed();
            tokio::select! {
                _ = kept.serve(hearing) => {}
                _ = closed => {}
            }
            kept.hang_up().await;
        });
        line
    }
}

impl Hears for Lines {
    fn hear<'a>(&'a self, recording: Recording<'a>) -> BoxFuture<'a, Result<Heard>> {
        async move {
            let mut line = self.open(recording.language);
            match line.ends(&resample(recording.pcm, recording.rate, RATE)) {
                // How long it may take is the caller's to say: a service that tells nothing is given up sooner.
                Some(coming) => coming.settled(Duration::from_secs(60 * 60)).await,
                None => Ok(Heard::default()),
            }
        }
        .boxed()
    }

    fn line(&self, language: Option<&str>) -> Option<Line> {
        Some(self.open(language))
    }
}

/// One ear's line at the service, as it stands.
struct Kept {
    service: Arc<dyn Speaks>,
    http: reqwest::Client,
    waits: Waits,
    /// The language the service is told.
    language: Option<String>,
    line: Option<Opened>,
}

struct Opened {
    socket: Socket,
    since: Instant,
    /// It is to be used no more.
    leaves: bool,
}

/// What is known of a phrase.
#[derive(Default)]
struct Said {
    settled: String,
    unsettled: String,
    /// The languages heard, with how many letters each.
    languages: Vec<(String, usize)>,
}

impl Said {
    fn settles(&mut self, words: &str, language: Option<String>) {
        self.settled.push_str(words);
        self.unsettled.clear();
        let Some(language) = language.as_deref().and_then(crate::languages::normalize) else { return };
        let letters = words.chars().filter(|c| c.is_alphabetic()).count();
        match self.languages.iter_mut().find(|(known, _)| *known == language) {
            Some((_, heard)) => *heard += letters,
            None => self.languages.push((language, letters)),
        }
    }

    fn words(&self) -> String {
        format!("{}{}", self.settled, self.unsettled).trim().to_string()
    }
}

impl Kept {
    /// The ear's phrases, one after another, until it is closed.
    async fn serve(&mut self, mut ear: Hearing) {
        // A connection takes longer than «да»: it is made before the first word.
        self.try_open().await;
        while let Some(order) = self.rest(&mut ear).await {
            let first = match order {
                Order::Sound(pcm) => pcm,
                Order::End(settled) => {
                    let _ = settled.send(Ok(Heard::default()));
                    continue;
                }
            };
            let mut ended = None;
            let heard = self.phrase(first, &mut ear, &mut ended).await;
            if let Err(why) = &heard {
                tracing::debug!(target: "speech", "a phrase by the line is lost: {why:#}");
                self.line = None;
            }
            // Broken before the phrase was over: the rest of it is nobody's here.
            while ended.is_none() {
                match ear.next().await {
                    Some(Order::Sound(_)) => {}
                    Some(Order::End(settled)) => ended = Some(settled),
                    None => return,
                }
            }
            if let Some(settled) = ended {
                let _ = settled.send(heard);
            }
            let old = |line: &Opened| line.leaves || line.since.elapsed() >= self.service.lasts();
            if self.line.as_ref().is_some_and(old) {
                self.hang_up().await;
                self.try_open().await;
            }
        }
    }

    async fn try_open(&mut self) {
        if let Err(why) = self.open().await {
            // The next phrase tries again and tells why.
            tracing::debug!(target: "speech", "no line yet: {why:#}");
        }
    }

    async fn open(&mut self) -> Result<()> {
        let (service, who) = (self.service.clone(), self.service.who());
        let (request, first) = (service.opens(&self.http), service.begins(self.language.as_deref()));
        let opened = async {
            let mut socket = connect(request, who).await?;
            socket.send(first).await.map_err(|why| anyhow!("{who}: {why}"))?;
            while service.answers() {
                let message = socket.next().await;
                if told_by(&*service, message)?.contains(&Told::Ready) {
                    break;
                }
            }
            Ok::<_, anyhow::Error>(socket)
        };
        let opened = tokio::time::timeout(OPENS_IN, opened).await;
        let socket = opened.map_err(|_| anyhow!("{who}: the line is not ready in {} s", OPENS_IN.as_secs()))??;
        self.line = Some(Opened { socket, since: Instant::now(), leaves: false });
        Ok(())
    }

    async fn hang_up(&mut self) {
        if let Some(mut line) = self.line.take() {
            let _ = tokio::time::timeout(CLOSES_IN, line.socket.close(None)).await;
        }
    }

    /// Between two phrases: the ear's next order. None: the ear is closed.
    async fn rest(&mut self, ear: &mut Hearing) -> Option<Order> {
        let tired = tokio::time::sleep(self.waits.speech);
        tokio::pin!(tired);
        loop {
            tokio::select! {
                biased;
                order = ear.next() => return order,
                message = next_of(&mut self.line) => match told_by(&*self.service, message) {
                    Ok(told) if told.contains(&Told::Leaves) => self.hang_up().await,
                    Ok(_) => {}
                    Err(why) => {
                        tracing::debug!(target: "speech", "the line is over: {why:#}");
                        self.line = None;
                    }
                },
                _ = &mut tired, if self.line.is_some() => self.hang_up().await,
            }
        }
    }

    /// One phrase from its first sound to its settled words. `ended`: who waits for them, once the phrase is over.
    async fn phrase(
        &mut self,
        first: Vec<i16>,
        ear: &mut Hearing,
        ended: &mut Option<oneshot::Sender<Result<Heard>>>,
    ) -> Result<Heard> {
        if self.line.is_none() {
            self.open().await?;
        }
        let (mut said, mut held) = (Said::default(), first);
        self.send(self.service.phrase()).await?;
        self.give(&mut held, AT_ONCE).await?;
        let (mut until, mut whole) = (Instant::now(), false);
        loop {
            tokio::select! {
                order = ear.next(), if ended.is_none() => match order {
                    Some(Order::Sound(pcm)) => {
                        held.extend(pcm);
                        self.give(&mut held, AT_ONCE).await?;
                    }
                    Some(Order::End(settled)) => {
                        *ended = Some(settled);
                        self.give(&mut held, 1).await?;
                        self.send(self.service.over()).await?;
                        until = Instant::now() + self.waits.words;
                    }
                    None => bail!("the ear is closed"),
                },
                message = next_of(&mut self.line) => {
                    for told in told_by(&*self.service, message)? {
                        match told {
                            Told::Settled(words, language) => said.settles(&words, language),
                            Told::Unsettled(words) => said.unsettled = words,
                            Told::Whole => whole |= ended.is_some(),
                            Told::Leaves => self.line.iter_mut().for_each(|line| line.leaves = true),
                            Told::Ready | Told::Refused(_) => {}
                        }
                    }
                    if whole && said.unsettled.is_empty() {
                        return Ok(self.heard(&said));
                    }
                    match ended {
                        None => ear.say(said.words()),
                        Some(_) if whole => until = Instant::now() + self.waits.last,
                        Some(_) if said.settled.is_empty() => until = Instant::now() + self.waits.words,
                        Some(_) => until = Instant::now() + self.waits.more,
                    }
                }
                _ = tokio::time::sleep_until(until), if ended.is_some() => {
                    if said.settled.is_empty() && !whole {
                        bail!("{} is silent for {} s", self.service.who(), self.waits.words.as_secs());
                    }
                    return Ok(self.heard(&said));
                }
            }
        }
    }

    /// The sound held goes, `least` samples in a message at least.
    async fn give(&mut self, held: &mut Vec<i16>, least: usize) -> Result<()> {
        while held.len() >= least {
            let rest = held.split_off(held.len().min(AT_ONCE));
            let piece = std::mem::replace(held, rest);
            self.send([self.service.sound(&piece)]).await?;
        }
        Ok(())
    }

    async fn send(&mut self, messages: impl IntoIterator<Item = Message>) -> Result<()> {
        let who = self.service.who();
        let line = self.line.as_mut().ok_or_else(|| anyhow!("{who}: no line"))?;
        for message in messages {
            line.socket.send(message).await.map_err(|why| anyhow!("{who}: {why}"))?;
        }
        Ok(())
    }

    fn heard(&self, said: &Said) -> Heard {
        let told = self.language.clone();
        let heard = said.languages.iter().max_by_key(|(_, letters)| *letters).map(|(language, _)| language.clone());
        let by_ear = heard.is_some() && (told.is_none() || self.service.hears_language());
        let language = if by_ear { heard } else { told };
        let language_by = language.as_ref().map(|_| if by_ear { LanguageBy::Detected } else { LanguageBy::Told });
        Heard { text: said.words(), language, language_by, words: Vec::new() }
    }
}

/// A service's next message, its JSON; None: it holds nothing for us. An error: the line is over.
pub(super) fn read(who: &str, message: Option<Result<Message, Error>>) -> Result<Option<Value>> {
    let bytes = match message {
        Some(Ok(Message::Text(text))) => text.into(),
        // One of them writes its JSON so.
        Some(Ok(Message::Binary(bytes))) => bytes,
        Some(Ok(Message::Close(Some(why)))) => {
            let words: String = why.reason.chars().take(200).collect();
            bail!("{who} hung up: {} {words}", u16::from(why.code));
        }
        Some(Ok(Message::Close(None))) | None => bail!("{who} hung up"),
        Some(Ok(_)) => return Ok(None),
        Some(Err(why)) => bail!("{who}: {why}"),
    };
    Ok(Some(serde_json::from_slice(&bytes).unwrap_or_default()))
}

/// What the service's next message tells. An error: the line is over.
fn told_by(service: &dyn Speaks, message: Option<Result<Message, Error>>) -> Result<Vec<Told>> {
    let who = service.who();
    let Some(message) = read(who, message)? else { return Ok(Vec::new()) };
    let told = service.tells(&message);
    match told.iter().find_map(|one| if let Told::Refused(why) = one { Some(why) } else { None }) {
        Some(why) => bail!("{who}: {}", why.chars().take(200).collect::<String>()),
        None => Ok(told),
    }
}

async fn next_of(line: &mut Option<Opened>) -> Option<Result<Message, Error>> {
    match line {
        Some(line) => line.socket.next().await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use duowave_hearing::line::Coming;
    use serde_json::json;

    use super::super::pretend::{line_service, Got, LineService};
    use super::*;

    /// A service with the plainest messages there can be.
    struct Plain(String);

    impl Speaks for Plain {
        fn who(&self) -> &'static str {
            "Plain"
        }
        fn opens(&self, http: &reqwest::Client) -> reqwest::RequestBuilder {
            http.get(&self.0)
        }
        fn begins(&self, _: Option<&str>) -> Message {
            Message::text("begin")
        }
        fn lasts(&self) -> Duration {
            Duration::from_secs(60)
        }
        fn sound(&self, pcm: &[i16]) -> Message {
            Message::binary(pcm.iter().flat_map(|sample| sample.to_le_bytes()).collect::<Vec<u8>>())
        }
        fn over(&self) -> Vec<Message> {
            vec![Message::text("over")]
        }
        fn tells(&self, message: &Value) -> Vec<Told> {
            let words = |name: &str| message[name].as_str().map(str::to_string);
            let settled = words("settled").map(|words| Told::Settled(words, None));
            let flag = |name: &str, told: Told| (message[name] == true).then_some(told);
            let told = [settled, words("unsettled").map(Told::Unsettled), flag("whole", Told::Whole)];
            told.into_iter().flatten().chain(flag("leaves", Told::Leaves)).collect()
        }
    }

    fn lines(service: &LineService) -> Lines {
        let waits = Waits {
            speech: Duration::from_millis(400),
            words: Duration::from_millis(400),
            more: Duration::from_millis(100),
            last: Duration::from_millis(50),
        };
        Lines { waits, ..Lines::new(Plain(service.url.clone()), crate::test_http()) }
    }

    fn tells(told: Value) -> Got {
        Got::Text(told.to_string())
    }

    fn is_over(message: &Got) -> bool {
        *message == Got::Text("over".into())
    }

    /// A tenth of a second of speech.
    fn tenths(count: usize) -> Vec<i16> {
        vec![7; AT_ONCE * count]
    }

    async fn text_of(coming: Option<Coming>) -> Result<String> {
        Ok(coming.expect("the phrase went").settled(Duration::from_secs(5)).await?.text)
    }

    #[tokio::test]
    async fn words_show_while_one_speaks_and_the_next_phrase_goes_by_the_same_line() {
        let service = line_service(|message| match message {
            Got::Binary(_) => vec![tells(json!({ "unsettled": "включи" }))],
            over if is_over(over) => vec![tells(json!({ "settled": "Включи свет.", "whole": true }))],
            _ => Vec::new(),
        })
        .await;
        let mut line = lines(&service).line(Some("ru")).unwrap();
        service.until(|lines| lines.iter().any(|line| line.messages.len() == 1)).await;
        assert_eq!(service.lines()[0].texts(), ["begin"], "the line is open before the first word, and silent");

        // A piece shorter than a tenth of a second waits for the next.
        line.grows(&tenths(1)[..900]);
        line.grows(&tenths(2)[..2_000]);
        line.changed().await;
        assert_eq!(line.words(), "включи");
        assert_eq!(service.lines()[0].sound().len(), 2 * AT_ONCE);
        assert_eq!(text_of(line.ends(&tenths(2))).await.unwrap(), "Включи свет.");
        assert_eq!(service.lines()[0].sound().len(), 2 * AT_ONCE * 2, "all of it, by the end");

        // Two phrases ended one right after another: the second goes once the words of the first are settled.
        let (first, second) = (line.ends(&tenths(1)), line.ends(&tenths(1)));
        assert_eq!(text_of(first).await.unwrap(), "Включи свет.");
        assert_eq!(text_of(second).await.unwrap(), "Включи свет.");
        assert_eq!(service.lines().len(), 1);
        drop(line);
        service.until(|lines| lines[0].closed).await;
    }

    #[tokio::test]
    async fn a_line_that_breaks_says_so_at_the_end_of_the_phrase_and_the_next_phrase_has_another() {
        let service = line_service({
            let phrases = std::sync::atomic::AtomicUsize::new(0);
            move |message| match message {
                Got::Binary(_) if phrases.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0 => vec![Got::Gone],
                over if is_over(over) => vec![tells(json!({ "settled": "Да.", "whole": true }))],
                _ => Vec::new(),
            }
        })
        .await;
        let mut line = lines(&service).line(None).unwrap();
        line.grows(&tenths(1));
        service.until(|lines| lines.iter().any(|line| line.closed)).await;
        line.grows(&tenths(2));
        let why = text_of(line.ends(&tenths(3))).await.unwrap_err().to_string();
        assert!(why.starts_with("Plain"), "{why}");
        assert_eq!(text_of(line.ends(&tenths(1))).await.unwrap(), "Да.");
        assert_eq!(service.lines().len(), 2);
        assert_eq!(service.lines()[1].sound().len(), 2 * AT_ONCE, "nothing of the phrase before");
    }

    #[tokio::test]
    async fn an_ear_that_waits_long_has_no_line_until_someone_speaks() {
        let service = line_service(|message| match is_over(message) {
            true => vec![tells(json!({ "settled": "Да.", "whole": true, "leaves": true }))],
            false => Vec::new(),
        })
        .await;
        let mut line = lines(&service).line(None).unwrap();
        service.until(|lines| lines.iter().any(|line| line.closed)).await;
        assert_eq!(service.lines().len(), 1, "it is not opened again for nothing");
        assert_eq!(text_of(line.ends(&tenths(1))).await.unwrap(), "Да.");
        // The service said that it leaves: the next line is opened at once, while nobody speaks.
        service.until(|lines| lines.len() == 3 && lines[1].closed).await;
    }

    #[tokio::test]
    async fn a_service_that_does_not_say_it_is_all_is_not_waited_for_long() {
        let service = line_service(|message| match message {
            over if is_over(over) => vec![tells(json!({ "settled": "Включи " })), tells(json!({ "settled": "свет." }))],
            _ => Vec::new(),
        })
        .await;
        let mut line = lines(&service).line(None).unwrap();
        assert_eq!(text_of(line.ends(&tenths(1))).await.unwrap(), "Включи свет.");
        let silent = line_service(|_| Vec::new()).await;
        let mut line = lines(&silent).line(None).unwrap();
        let why = text_of(line.ends(&tenths(1))).await.unwrap_err().to_string();
        assert!(why.starts_with("Plain is silent"), "{why}");
    }

    #[tokio::test]
    async fn an_address_with_no_line_behind_it_is_told_and_never_named() {
        let service = super::super::pretend::service(|_| (StatusCode::UNAUTHORIZED, b"no such key".to_vec())).await;
        let http = crate::test_http();
        let why = connect(http.get(format!("{}/?key=secret", service.url)), "Plain").await.unwrap_err().to_string();
        assert_eq!(why, "Plain: HTTP 401 no such key");
        let why = format!("{:#}", connect(http.get("http://127.0.0.1:9/?key=secret"), "Plain").await.unwrap_err());
        assert!(!why.contains("secret"), "{why}");
    }
}
