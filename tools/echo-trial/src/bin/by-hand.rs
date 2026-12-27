//! The check by hand: our phrases are played aloud and heard by a microphone chosen by name, then each canceller is
//! asked what it leaves. It plays sound and opens the microphone, so only a person at the computer runs it.
//!
//!   by-hand list                                             the microphones and the loudspeakers, nothing opened
//!   by-hand record --sound <folder> --to <folder>            plays and records, then judges
//!   by-hand judge --to <folder>                              judges a recording made before
//!
//! `--asr <program> --model <gguf>` count the words, and `--said <text>` tells what the person read aloud, over and
//! over, in the second round (read-aloud-ru.txt): how much of it is kept then. The recording stays in the folder given, outside git; delete it
//! when the numbers are written down.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use duowave_capture::{input_devices, Choice, Frame, Microphone};
use duowave_hearing::echo::OwnEcho;
use echo_trial::app::{chances, pause, Rule};
use echo_trial::cancel::{run, Kind, FRAME, RATE};
use echo_trial::hear::{shared, words, Recognizer};
use echo_trial::sound::{self, db, power};

/// Quiet before the first phrase and after the last one.
const QUIET: usize = RATE * 2;
const GAP: usize = RATE * 8 / 10;

fn main() {
    let mut given = std::env::args().skip(1);
    let what = given.next().unwrap_or_default();
    let mut named: BTreeMap<String, PathBuf> = BTreeMap::new();
    while let (Some(name), Some(value)) = (given.next(), given.next()) {
        named.insert(name, value.into());
    }
    let mut need = |name: &str| named.remove(name).unwrap_or_else(|| panic!("{name} is needed"));
    match what.as_str() {
        "list" => {
            println!("Microphones:");
            for device in input_devices().expect("the microphones are listed") {
                println!("  {}{}", device.name, if device.default { "  (the system's)" } else { "" });
            }
            println!("Loudspeakers and headphones:");
            for device in cpal::default_host().output_devices().expect("the outputs are listed") {
                println!("  {}", name_of(&device));
            }
        }
        "record" => {
            let (sound, to) = (need("--sound"), need("--to"));
            std::fs::create_dir_all(&to).expect("the folder is made");
            record(&sound, &to);
            judge(&to, named.remove("--asr").zip(named.remove("--model")), None);
        }
        "judge" => {
            let to = need("--to");
            let said = named.remove("--said").map(|file| std::fs::read_to_string(file).expect("the text read aloud"));
            judge(&to, named.remove("--asr").zip(named.remove("--model")), said.as_deref());
        }
        _ => panic!("list, record or judge"),
    }
}

fn name_of(device: &cpal::Device) -> String {
    device.description().map(|told| told.name().to_string()).unwrap_or_else(|_| "unnamed".into())
}

fn ask(question: &str) -> String {
    print!("{question} ");
    std::io::stdout().flush().expect("the terminal");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line).expect("the terminal");
    line.trim().to_string()
}

fn pick(what: &str, names: &[String]) -> usize {
    println!("\n{what}:");
    for (at, name) in names.iter().enumerate() {
        println!("  {}. {name}", at + 1);
    }
    loop {
        if let Some(at) = ask("Number:").parse::<usize>().ok().filter(|at| (1..=names.len()).contains(at)) {
            return at - 1;
        }
    }
}

/// The phrases one after another, and where each is.
fn phrases(folder: &Path) -> (Vec<f32>, Vec<(usize, usize)>) {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder.join("ours"))
        .expect("the phrases' folder")
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "wav"))
        .collect();
    files.sort();
    let mut samples = vec![0.0; QUIET];
    let mut at = Vec::new();
    for file in files {
        let phrase = sound::at_level(&sound::read(&file), -20.0);
        at.push((samples.len(), samples.len() + phrase.len()));
        samples.extend(phrase);
        samples.extend(vec![0.0; GAP]);
    }
    samples.extend(vec![0.0; QUIET - GAP]);
    (samples, at)
}

fn record(folder: &Path, to: &Path) {
    let microphones = input_devices().expect("the microphones are listed");
    let microphone =
        &microphones[pick("Which microphone listens", &microphones.iter().map(|d| d.name.clone()).collect::<Vec<_>>())];
    let outputs: Vec<cpal::Device> = cpal::default_host().output_devices().expect("the outputs are listed").collect();
    let output = &outputs[pick("Where it plays", &outputs.iter().map(name_of).collect::<Vec<_>>())];
    let (samples, _) = phrases(folder);
    let secs = samples.len() / RATE;
    println!("\nTwo rounds of {secs} s each. The loudness is the computer's own: set it as you listen to DuoWave.");
    for (round, told) in [
        ("alone", "Round 1. Say nothing: only the computer speaks."),
        ("over", "Round 2. Speak over it, from its second phrase on: read anything aloud, as you would talk to it."),
    ] {
        println!("\n{told}");
        ask("Enter begins it.");
        // The app's own way to the microphone: frames timed on the computer's clock.
        let heard: Arc<Mutex<Vec<Frame>>> = Arc::default();
        let taken = heard.clone();
        let open =
            Microphone::open(&Choice::Named(microphone.id.clone()), move |frame| taken.lock().unwrap().push(frame))
                .unwrap_or_else(|error| panic!("the microphone did not open: {error}"));
        std::thread::sleep(Duration::from_millis(500));
        let began = play(output, &samples).unwrap_or_else(|error| panic!("the sound did not play: {error}"));
        let since = began.saturating_duration_since(open.started());
        std::thread::sleep(Duration::from_millis(300));
        drop(open);
        // The microphone's sound from the moment the first sample was to sound, on one clock with what was played.
        let mut track = vec![0.0f32; samples.len()];
        for frame in heard.lock().unwrap().iter() {
            let at = (frame.at.as_secs_f64() - since.as_secs_f64()) * RATE as f64;
            for (n, &sample) in frame.pcm.iter().enumerate() {
                if let Some(slot) = usize::try_from(at.round() as i64 + n as i64).ok().and_then(|at| track.get_mut(at))
                {
                    *slot = f32::from(sample) / 32768.0;
                }
            }
        }
        sound::write(&to.join(format!("{round}-played.wav")), &samples);
        sound::write(&to.join(format!("{round}-heard.wav")), &track);
        println!("Recorded.");
    }
    let at: Vec<String> = phrases(folder).1.iter().map(|(from, to)| format!("{from} {to}")).collect();
    std::fs::write(to.join("phrases.txt"), at.join("\n")).expect("the phrases' places are written");
}

/// Plays it to the end; when its first sample was to sound.
fn play(device: &cpal::Device, samples: &[f32]) -> Result<Instant, String> {
    let config = device.default_output_config().map_err(|error| error.to_string())?;
    let (rate, channels) = (config.sample_rate() as usize, usize::from(config.channels()));
    let count = samples.len() * rate / RATE;
    // Straight lines between samples, as the app's port plays.
    let spread: Vec<f32> = (0..count)
        .map(|n| {
            let at = n as f64 * RATE as f64 / rate as f64;
            let (low, part) = (at as usize, at.fract() as f32);
            samples[low] * (1.0 - part) + samples.get(low + 1).copied().unwrap_or(0.0) * part
        })
        .collect();
    let feed = Feed { spread: Arc::new(spread), at: Arc::default(), began: Arc::default(), channels };
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(device, config.config(), feed.clone()),
        SampleFormat::I16 => build::<i16>(device, config.config(), feed.clone()),
        SampleFormat::I32 => build::<i32>(device, config.config(), feed.clone()),
        other => return Err(format!("the output takes samples as {other}")),
    }
    .map_err(|error| error.to_string())?;
    stream.play().map_err(|error| error.to_string())?;
    while feed.at.load(Ordering::SeqCst) < feed.spread.len() {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::thread::sleep(Duration::from_millis(400));
    let began = *feed.began.lock().unwrap();
    began.ok_or_else(|| "the output never asked for sound".to_string())
}

#[derive(Clone)]
struct Feed {
    spread: Arc<Vec<f32>>,
    at: Arc<AtomicUsize>,
    began: Arc<Mutex<Option<Instant>>>,
    channels: usize,
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    feed: Feed,
) -> Result<cpal::Stream, cpal::Error> {
    device.build_output_stream(
        config,
        move |data: &mut [T], told: &cpal::OutputCallbackInfo| {
            let mut at = feed.at.load(Ordering::Relaxed);
            if at == 0 {
                let ahead = told.timestamp().playback.duration_since(told.timestamp().callback);
                *feed.began.lock().unwrap() = Some(Instant::now() + ahead);
            }
            for slots in data.chunks_mut(feed.channels) {
                let sample = feed.spread.get(at).copied().unwrap_or(0.0);
                slots.fill(T::from_sample(sample));
                at += 1;
            }
            feed.at.store(at, Ordering::SeqCst);
        },
        |error| eprintln!("the output: {error}"),
        None,
    )
}

/// How late the microphone hears what is played, ms, by where the two are most alike; and how alike.
fn lateness(played: &[f32], heard: &[f32]) -> (f64, f64) {
    let best = (0..RATE * 6 / 10)
        .step_by(4)
        .map(|late| {
            let (mut both, mut a, mut b) = (0.0f64, 0.0f64, 0.0f64);
            for n in (0..played.len().min(heard.len()) - late).step_by(3) {
                let (p, h) = (f64::from(played[n]), f64::from(heard[n + late]));
                (both, a, b) = (both + p * h, a + p * p, b + h * h);
            }
            (late, both.abs() / (a * b).sqrt().max(1e-12))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap_or((0, 0.0));
    (best.0 as f64 * 1000.0 / RATE as f64, best.1)
}

fn judge(folder: &Path, asr: Option<(PathBuf, PathBuf)>, said: Option<&str>) {
    let mut recognizer = asr.map(|(program, model)| Recognizer::start(&program, &model));
    let at: Vec<(usize, usize)> = std::fs::read_to_string(folder.join("phrases.txt"))
        .expect("phrases.txt")
        .lines()
        .filter_map(|line| line.split_once(' ').and_then(|(from, to)| Some((from.parse().ok()?, to.parse().ok()?))))
        .collect();
    for round in ["alone", "over"] {
        let read = |what: &str| sound::read(&folder.join(format!("{round}-{what}.wav")));
        let (played, heard) = (read("played"), read("heard"));
        let (late, alike) = lateness(&played, &heard);
        println!(
            "\n{round}: the microphone hears it {late:.0} ms late (alike {alike:.2}), the room before it {:.0} dB",
            db(power(&heard[..RATE]))
        );
        // Is there an echo at all? The first second of our speech against the quiet before it.
        let begins = sound::active(&played).iter().position(|&on| on).unwrap_or(0) * FRAME;
        let first = begins + (late * RATE as f64 / 1000.0).min(RATE as f64 / 10.0) as usize;
        println!(
            "  the first second of our speech is {:+.0} dB to the room before it",
            db(power(&heard[first..first + RATE])) - db(power(&heard[..RATE]))
        );
        // The same by the sound itself: where our speech is found in the microphone, second by second.
        let told: Vec<String> = (0..played.len() / RATE)
            .map(|at| at * RATE..(at + 1) * RATE)
            .filter(|piece| db(power(&played[piece.clone()])) > -35.0)
            .map(|piece| sound::found(&played[piece.clone()], &heard[piece]))
            .map(|(at, stands)| format!("{at:.0}/{stands:.0}"))
            .collect();
        println!("  found each second, ms/how clearly: {}", told.join(" "));
        let kinds = [Kind::None, Kind::Sonora, Kind::Aec3, Kind::SonoraTail];
        let mut outs: Vec<(&str, Vec<f32>)> =
            kinds.iter().map(|kind| (kind.name(), run(&mut *kind.make(), &played, &heard))).collect();
        outs.push(("the app's own line", as_the_app(&played, &heard, &at)));
        for (name, out) in outs {
            let chances = chances(&out);
            let over: Vec<&[f32]> = at.iter().map(|&(from, to)| &out[from..to]).collect();
            let level = db(over.iter().map(|part| power(part)).sum::<f64>() / over.len() as f64);
            let paused =
                |rule| at.iter().filter(|&&(from, to)| pause(&out, &chances, from, to, rule).is_some()).count();
            let mut line = format!(
                "  {:<20} level while it speaks {level:.0} dB, pauses itself in {} of {} phrases now, {} with Silero",
                name,
                paused(Rule::Now),
                at.len(),
                paused(Rule::Silero)
            );
            let mut texts = Vec::new();
            if let Some(recognizer) = recognizer.as_mut() {
                let (mut said, mut ours) = (0, 0);
                for &(from, to) in &at {
                    said += words(&recognizer.hear(&played[from..to])).len();
                    let text = recognizer.hear(&out[from..(to + RATE / 2).min(out.len())]);
                    ours += words(&text).len();
                    texts.push(text);
                }
                line += &format!(", {ours} words heard ({said} were played)");
            }
            println!("{line}");
            if let (Some(recognizer), Some(said), "over") = (recognizer.as_mut(), said, round) {
                // The whole round in one piece, the answer never stopping: the hard case.
                let heard = words(&recognizer.hear(&out));
                let ours = words(&recognizer.hear(&played));
                let read: Vec<String> = words(said).into_iter().cycle().take(heard.len() + 40).collect();
                let theirs = shared(&heard, &read);
                // Read till the last word that was understood.
                let till = shared(&read, &heard).iter().rposition(|&theirs| theirs).map_or(0, |at| at + 1);

                let rest: Vec<String> =
                    heard.iter().zip(&theirs).filter(|(_, theirs)| !**theirs).map(|(word, _)| word.clone()).collect();
                let of_ours = shared(&rest, &ours).into_iter().filter(|&ours| ours).count();
                println!(
                    "      as one piece: {} words of the {till} read, {of_ours} of ours, {} neither",
                    theirs.iter().filter(|&&theirs| theirs).count(),
                    rest.len() - of_ours
                );
                println!("      not of the text: {}", rest.join(" "));
            }
            for text in texts.iter().filter(|text| !text.is_empty()) {
                println!("      {text}");
            }
        }
    }
}

/// What the app itself makes of it (duowave_hearing::echo::own): each phrase an answer of its own, the sounds told in
/// blocks of 100 ms as a Mac's taps give them.
fn as_the_app(played: &[f32], heard: &[f32], phrases: &[(usize, usize)]) -> Vec<f32> {
    const BLOCK: usize = RATE / 10;
    let whole = |sound: &[f32]| -> Vec<i16> { sound.iter().map(|&s| (s.clamp(-1.0, 1.0) * 32767.0) as i16).collect() };
    let (sender, receiver) = std::sync::mpsc::channel();
    let echo = OwnEcho::new(move |pcm| sender.send(pcm).unwrap_or_default()).expect("the canceller's thread");
    let begins = Instant::now();
    echo.begins();
    let mut sounds = false;
    for (n, (ours, theirs)) in played.chunks(BLOCK).zip(heard.chunks(BLOCK)).enumerate() {
        let (from, at) = (n * BLOCK, begins + Duration::from_secs_f64((n * BLOCK) as f64 / RATE as f64));
        let now = phrases.iter().any(|&(begin, end)| from + BLOCK > begin && from < end);
        if now != sounds {
            sounds = now;
            echo.sounds(now);
        }
        echo.heard(at, whole(theirs));
        echo.played(0, at, whole(ours));
    }
    echo.sounds(false);
    drop(echo);
    receiver.iter().flatten().map(|sample| f32::from(sample) / 32768.0).collect()
}
