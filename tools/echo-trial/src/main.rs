//! A trial of software echo cancellers for the computer's ear (docs/plans/echo-canceller.md), without a microphone:
//! our synthesized speech is what is played, its echo is made (delay, room, loudness, clipping, two clocks), a person
//! speaks over it, and each canceller is asked what it leaves.
//!
//! echo-trial <what> --sound <folder of prepare.sh> [--asr <program> --model <gguf>] [--out <folder>]
//!   alone   nobody speaks: the echo left, how soon, our own words still heard, false pauses of the answer
//!   over    a person speaks over the answer: their words kept, ours heard among them
//!   plain   no echo at all: nothing plays, or it plays into headphones: what the canceller does to a person's voice
//!   range   how early or late the echo may come against the reference
//!   long    an answer of three minutes, the microphone and the loudspeaker on two clocks
//!   tune    sonora's settings against each other
//!   trace   the level over time as a canceller settles
//!   stops   scraps of our own answer taken for «stop», and a person's short «stop» over it (`people`: such words)
//!   made    a made recording for `by-hand judge`
//!   cost    the time for 10 ms of sound on one thread

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

use echo_trial::app::{chances, hushes, pause, pieces, verdict, voiced, Rule, Verdict};
use echo_trial::cancel::{run, Kind, FRAME, RATE};
use echo_trial::hear::{shared, words, Recognizer};
use echo_trial::sound::{self, Way};

/// Our voice as it is played, dB of full scale while it speaks.
const PLAYED_DB: f64 = -20.0;
/// The person's voice at the microphone.
const PERSON_DB: f64 = -30.0;
/// The microphone's own noise and the room's.
const NOISE_DB: f64 = -62.0;
/// Between our phrases.
const GAP: usize = RATE * 8 / 10;

struct Track {
    samples: Vec<f32>,
    /// Where each phrase is.
    phrases: Vec<(usize, usize)>,
}

struct Material {
    played: Track,
    people: Vec<Vec<f32>>,
    /// Small rooms first, then medium ones.
    rooms: Vec<Vec<f32>>,
}

fn files(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "wav"))
        .collect();
    files.sort();
    files
}

impl Material {
    fn read(folder: &Path) -> Material {
        let mut samples = vec![0.0; GAP];
        let mut phrases = Vec::new();
        for file in files(&folder.join("ours")) {
            let phrase = sound::at_level(&sound::read(&file), PLAYED_DB);
            phrases.push((samples.len(), samples.len() + phrase.len()));
            samples.extend(phrase);
            samples.extend(vec![0.0; GAP]);
        }
        let mut rooms: Vec<(bool, Vec<f32>)> = files(&folder.join("rooms"))
            .iter()
            .map(|file| (file.to_string_lossy().contains("medium"), sound::read(file)))
            .collect();
        rooms.sort_by_key(|(medium, _)| *medium);
        Material {
            played: Track { samples, phrases },
            people: files(&folder.join("people")).iter().map(|file| sound::read(file)).collect(),
            rooms: rooms.into_iter().map(|(_, room)| room).collect(),
        }
    }
}

/// The loudspeaker: its name, the echo's level at the microphone, the share of samples it clips.
const LOUDNESS: [(&str, f64, f64); 3] = [("quiet", -40.0, 0.0), ("middle", -30.0, 0.0), ("loud", -20.0, 0.01)];

/// Work shared out among threads, the results in their order.
fn spread<T: Send, R: Send>(work: Vec<T>, each: impl Fn(T) -> R + Sync) -> Vec<R> {
    let count = work.len();
    let queue = Mutex::new(work.into_iter().enumerate());
    let done = Mutex::new((0..count).map(|_| None).collect::<Vec<Option<R>>>());
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| loop {
                let next = queue.lock().unwrap().next();
                let Some((at, item)) = next else { return };
                let result = each(item);
                done.lock().unwrap()[at] = Some(result);
            });
        }
    });
    done.into_inner().unwrap().into_iter().map(|result| result.expect("done")).collect()
}

#[derive(Clone, Copy)]
struct Case {
    way: Way,
    loudness: &'static str,
    room: usize,
    kind: Kind,
}

struct Left {
    /// The echo taken away after the first three seconds, dB, and what is left, dB of full scale.
    taken: f64,
    left: f64,
    /// From the start of our speech until the echo is 15 dB down, or at the noise, and stays so for a second.
    settled: f64,
    sound: Vec<f32>,
    /// Silero's chances over the sound.
    chances: Vec<f32>,
}

fn alone_case(material: &Material, case: Case) -> Left {
    let played = &material.played.samples;
    let echo = sound::echo(played, &material.rooms[case.room], case.way);
    let noise = sound::noise(played.len(), NOISE_DB, 7);
    let heard = sound::mix(&[&echo, &noise]);
    let out = run(&mut *case.kind.make(), played, &heard);
    let on = sound::active(&echo);
    let frames: Vec<(f64, f64, bool)> = heard
        .chunks_exact(FRAME)
        .zip(out.chunks_exact(FRAME))
        .zip(&on)
        .map(|((heard, out), on)| (sound::power(heard), sound::power(out), *on))
        .collect();
    let mean = |frames: &[(f64, f64, bool)]| {
        let (mut heard, mut out, mut count) = (0.0, 0.0, 0usize);
        for (h, o, _) in frames.iter().filter(|(_, _, on)| *on) {
            (heard, out, count) = (heard + h, out + o, count + 1);
        }
        (sound::db(heard / count.max(1) as f64), sound::db(out / count.max(1) as f64), count)
    };
    let (before, left, _) = mean(&frames[300..]);
    let first = on.iter().position(|&on| on).unwrap_or(0);
    let settled = (first..frames.len() - 100)
        .find(|&at| {
            let (before, left, count) = mean(&frames[at..at + 100]);
            count > 30 && (before - left > 15.0 || left < NOISE_DB + 6.0)
        })
        .map_or(f64::INFINITY, |at| (at - first) as f64 / 100.0);
    Left { taken: before - left, left, settled, chances: chances(&out), sound: out }
}

/// The level each fifth of a second, before and after: how the settling looks.
fn trace(args: &Args) {
    let material = Material::read(&args.sound);
    for (delay_ms, room, ppm) in [(20.0, 1, 0.0), (300.0, 1, 0.0), (100.0, 4, 50.0), (300.0, 4, 200.0)] {
        let way = Way { delay_ms, level_db: -20.0, clipped: 0.01, ppm, jump: None };
        println!("delay {delay_ms} ms, room {room}, {ppm} ppm");
        for kind in KINDS {
            let left = alone_case(&material, Case { way, loudness: "loud", room, kind });
            let line: Vec<String> = left.sound[..RATE * 7]
                .chunks_exact(RATE / 5)
                .map(|part| format!("{:.0}", sound::db(sound::power(part))))
                .collect();
            println!("  {:<30} settled {:>4.1}  {}", kind.name(), left.settled, line.join(" "));
        }
    }
}

/// A person speaks over the second phrase, from its second and a half on, and the app does what it does: it pauses the
/// answer, hears the words, goes on or stops. What the person says is counted over all of their nine seconds.
fn over(args: &Args, kinds: &[Kind]) {
    let material = Material::read(&args.sound);
    let (program, model) = args.asr.as_ref().expect("--asr and --model: this count is of words");
    let mut recognizer = Recognizer::start(program, model);
    let voices = duowave_hearing::voices::model::Voices::load().expect("the voices' model loads");
    let print = |sound: &[f32]| {
        let (speech, secs) = duowave_hearing::voices::speech(sound)?;
        voices.print(speech, secs).ok()
    };
    let from = material.played.phrases[1].0;
    let began = from + RATE * 3 / 2;
    let long = RATE * 9;
    let end = began + long + RATE / 2;
    let ours = recognizer.hear(&material.played.samples[from..end]);
    let our_words = words(&ours);

    let mut cases = Vec::new();
    for (who, person) in material.people.iter().enumerate() {
        for (level_at, level) in [-24.0, PERSON_DB, -36.0].into_iter().enumerate() {
            for (loud_at, loudness) in LOUDNESS.into_iter().enumerate() {
                let person = sound::at_level(&person[..long.min(person.len())], level);
                cases.push((who, person, level, loudness, (who + level_at + loud_at) % 6));
            }
        }
    }
    let noise = sound::noise(material.played.samples.len(), NOISE_DB, 11);
    // What the microphone hears when the answer stops at a moment, None — never.
    let heard = |person: &[f32], loudness: (&str, f64, f64), room: usize, stops: Option<usize>| {
        let mut played = material.played.samples.clone();
        let way = Way { delay_ms: 100.0, level_db: loudness.1, clipped: loudness.2, ppm: 50.0, jump: None };
        let mut echo = sound::echo(&played, &material.rooms[room], way);
        if let Some(stops) = stops {
            // The room rings on for a moment after the loudspeaker: the echo of what was played till then.
            played[stops..].fill(0.0);
            let cut = sound::echo_plain(&played, &material.rooms[room], way);
            let same = echo[from..stops].iter().zip(&cut[from..stops]).map(|(a, b)| f64::from(a * b)).sum::<f64>()
                / cut[from..stops].iter().map(|b| f64::from(b * b)).sum::<f64>().max(1e-12);
            echo = cut.iter().map(|&s| s * same as f32).collect();
        }
        let mut near = vec![0.0; played.len()];
        near[began..began + person.len()].copy_from_slice(person);
        (played, sound::mix(&[&near, &echo, &noise]), sound::mix(&[&near, &noise]))
    };
    let done = spread(cases, |(who, person, level, loudness, room)| {
        let (played, with_echo, alone) = heard(&person, loudness, room, None);
        let outs: Vec<(Vec<f32>, Vec<f32>)> = kinds
            .iter()
            .map(|kind| {
                let out = run(&mut *kind.make(), &played, &with_echo);
                let chances = chances(&out[..end]);
                (out, chances)
            })
            .collect();
        (who, person, level, loudness, room, alone, outs)
    });
    #[derive(Default)]
    struct Row {
        cases: usize,
        said: usize,
        /// All their words with the answer going on to its end, and ours among them.
        kept: usize,
        ours: usize,
        /// By each rule: the seconds until the answer stopped for them, and their words then.
        stopped: [Vec<f64>; 2],
        then: [usize; 2],
        /// Whose voice the first two seconds are, against the person's clean ones: same, unsure, another's.
        voice: [usize; 3],
        likes: Vec<f64>,
    }
    let mut rows: BTreeMap<(usize, String, usize), Row> = BTreeMap::new();
    for (who, person, level, loudness, room, alone, outs) in &done {
        let said = words(&recognizer.hear(&alone[began - 1600..end]));
        // The talk's sample: their last four seconds, with nothing played.
        let talker =
            print(&alone[began + long - RATE * 4..end]).map(|print| duowave_hearing::voices::Talker::new(&print));
        for (kind, (out, chances)) in outs.iter().enumerate() {
            let theirs = |recognizer: &mut Recognizer, sound: &[f32]| {
                let heard = words(&recognizer.hear(sound));
                let marks = shared(&heard, &said);
                let rest: Vec<String> =
                    heard.iter().zip(&marks).filter(|(_, kept)| !**kept).map(|(word, _)| word.clone()).collect();
                (
                    marks.iter().filter(|&&kept| kept).count(),
                    shared(&rest, &our_words).into_iter().filter(|&ours| ours).count(),
                )
            };
            let (kept, of_ours) = theirs(&mut recognizer, &out[began - 1600..end]);
            let mut stopped = [None; 2];
            let mut then = [kept; 2];
            for (rule_at, rule) in RULES.into_iter().enumerate() {
                let mut listens = from;
                while let Some(at) = pause(out, chances, listens, end, rule) {
                    let text = recognizer.hear(&out[listens..at]);
                    if at > began + RATE / 10 && verdict(&text, &ours) == Verdict::Cut {
                        stopped[rule_at] = Some(at);
                        break;
                    }
                    listens = at + ASIDE;
                }
                if let Some(at) = stopped[rule_at] {
                    let (played, sound, _) = heard(person, *loudness, *room, Some(at));
                    let out = run(&mut *kinds[kind].make(), &played, &sound);
                    then[rule_at] = theirs(&mut recognizer, &out[began - 1600..end]).0;
                    if let (Some(folder), true) = (&args.out, *who < 2 && rule == Rule::Silero) {
                        sound::write(
                            &folder.join(format!("over-{who}-person{level}-{}-{kind}.wav", loudness.0)),
                            &out[from..end],
                        );
                    }
                }
            }
            let judged =
                talker.as_ref().and_then(|talker| Some(talker.judge(&print(&out[began..began + RATE * 5 / 2])?)));
            let louder = level - loudness.1;
            for key in [
                (0, "all".to_string()),
                (1 + (30.0 - louder) as usize, format!("the person {louder:+.0} dB to the echo")),
            ] {
                let row = rows.entry((key.0, key.1, kind)).or_default();
                row.cases += 1;
                row.said += said.len();
                row.kept += kept;
                row.ours += of_ours;
                for rule in 0..RULES.len() {
                    row.then[rule] += then[rule];
                    row.stopped[rule].extend(stopped[rule].map(|at| (at - began) as f64 / RATE as f64));
                }
                if let Some((voice, like)) = judged {
                    row.likes.push(f64::from(like));
                    row.voice[match voice {
                        duowave_hearing::voices::Voice::Same => 0,
                        duowave_hearing::voices::Voice::Unsure => 1,
                        duowave_hearing::voices::Voice::Other => 2,
                    }] += 1;
                }
            }
        }
    }
    println!("{} people, {} words of ours in the window\n", material.people.len(), our_words.len());
    println!("| Case | Canceller | Their words kept, the answer never stopping | Our words among them, of {} | The answer stops for them, now | … after, s: middle (slowest tenth) | … their words then | With Silero it stops | … after, s | … their words then | Voice: theirs / nobody can tell / another's | likeness |", our_words.len());
    println!("|---|---|---|---|---|---|---|---|---|---|---|---|");
    for ((_, name, kind), row) in &rows {
        let rule = |at: usize| {
            format!(
                "{} | {:.1} ({:.1}) | {}",
                percent(row.stopped[at].len(), row.cases),
                middle(&row.stopped[at], 0.5),
                middle(&row.stopped[at], 0.9),
                percent(row.then[at], row.said)
            )
        };
        println!(
            "| {name} | {} | {} | {:.1} | {} | {} | {} / {} / {} | {:.2} |",
            kinds[*kind].name(),
            percent(row.kept, row.said),
            row.ours as f64 / row.cases as f64,
            rule(0),
            rule(1),
            row.voice[0],
            row.voice[1],
            row.voice[2],
            middle(&row.likes, 0.5),
        );
    }
}

/// A made recording in the shape by-hand leaves one, so that its judging is tried without a microphone.
fn made(args: &Args) {
    let material = Material::read(&args.sound);
    let out = args.out.as_ref().expect("--out");
    let mut played = vec![0.0; RATE * 2 - GAP];
    let before = played.len();
    played.extend(&material.played.samples);
    let way = Way { delay_ms: 60.0, level_db: -25.0, clipped: 0.01, ppm: 80.0, jump: None };
    let echo = sound::echo(&played, &material.rooms[3], way);
    let noise = sound::noise(played.len(), NOISE_DB, 3);
    let mut near = vec![0.0; played.len()];
    let from = before + material.played.phrases[1].0 + RATE;
    let person = sound::at_level(&material.people[0], PERSON_DB);
    near[from..from + person.len()].copy_from_slice(&person);
    for (round, heard) in [("alone", sound::mix(&[&echo, &noise])), ("over", sound::mix(&[&near, &echo, &noise]))] {
        sound::write(&out.join(format!("{round}-played.wav")), &played);
        sound::write(&out.join(format!("{round}-heard.wav")), &heard);
    }
    let at: Vec<String> =
        material.played.phrases.iter().map(|(from, to)| format!("{} {}", from + before, to + before)).collect();
    std::fs::write(out.join("phrases.txt"), at.join("\n")).expect("the phrases' places are written");
}

/// The time for 10 ms of sound on one thread: the reference and the microphone's frame.
fn cost(args: &Args) {
    let material = Material::read(&args.sound);
    let way = Way { delay_ms: 100.0, level_db: -25.0, clipped: 0.01, ppm: 50.0, jump: None };
    let echo = sound::echo(&material.played.samples, &material.rooms[3], way);
    println!("| Canceller | 10 ms of sound: mean, µs | slowest in a hundred | slowest | One core |");
    println!("|---|---|---|---|---|");
    for kind in [Kind::Sonora, Kind::Aec3, Kind::SonoraTail, Kind::SonoraLong] {
        let mut canceller = kind.make();
        let mut times: Vec<f64> = Vec::new();
        for _ in 0..3 {
            for (played, heard) in material.played.samples.chunks_exact(FRAME).zip(echo.chunks_exact(FRAME)) {
                let mut heard = heard.to_vec();
                let started = Instant::now();
                canceller.reference(played);
                canceller.cancel(&mut heard);
                times.push(started.elapsed().as_secs_f64() * 1e6);
            }
        }
        let mean = times.iter().sum::<f64>() / times.len() as f64;
        println!(
            "| {} | {mean:.0} | {:.0} | {:.0} | {:.2} % |",
            kind.name(),
            middle(&times, 0.99),
            middle(&times, 1.0),
            mean / 100.0
        );
    }
}

/// No echo at the microphone: the person's words with a canceller against the same words without one.
fn plain(args: &Args) {
    let material = Material::read(&args.sound);
    let (program, model) = args.asr.as_ref().expect("--asr and --model: this count is of words");
    let mut recognizer = Recognizer::start(program, model);
    let from = material.played.phrases[1].0;
    let played = &material.played.samples[..from + RATE * 11];
    let silence = vec![0.0; played.len()];
    let noise = sound::noise(played.len(), NOISE_DB, 11);
    let kinds = [Kind::Sonora, Kind::Aec3, Kind::SonoraTail];
    println!("| No echo | Canceller | The person's words kept |");
    println!("|---|---|---|");
    for (name, reference) in [("nothing plays", &silence[..]), ("headphones", played)] {
        let mut kept = [0usize; 3];
        let mut all = 0;
        for person in &material.people {
            for level in [-24.0, PERSON_DB, -36.0] {
                let mut near = vec![0.0; from];
                near.extend(sound::at_level(person, level));
                near.resize(played.len(), 0.0);
                let heard = sound::mix(&[&near, &noise]);
                let said = words(&recognizer.hear(&heard[from..]));
                all += said.len();
                for (at, kind) in kinds.into_iter().enumerate() {
                    let out = run(&mut *kind.make(), reference, &heard);
                    kept[at] +=
                        shared(&words(&recognizer.hear(&out[from..])), &said).into_iter().filter(|&kept| kept).count();
                }
            }
        }
        for (at, kind) in kinds.into_iter().enumerate() {
            println!("| {name} | {} | {} |", kind.name(), percent(kept[at], all));
        }
    }
}

/// The echo from early to very late against the reference: how far the two may be apart.
fn range(args: &Args) {
    let material = Material::read(&args.sound);
    let kinds = [Kind::Sonora, Kind::Aec3, Kind::SonoraTail];
    println!("| The echo comes after the reference by, ms | {} |", kinds.map(Kind::name).join(" | "));
    println!("|---|---|---|---|");
    for delay_ms in [-40.0, -20.0, -10.0, 0.0, 20.0, 300.0, 400.0, 450.0, 500.0, 600.0] {
        let taken = spread(kinds.to_vec(), |kind| {
            let taken: Vec<f64> = [0, 2, 3, 5]
                .into_iter()
                .map(|room| {
                    let way = Way { delay_ms, level_db: -25.0, clipped: 0.0, ppm: 50.0, jump: None };
                    alone_case(&material, Case { way, loudness: "middle", room, kind }).taken
                })
                .collect();
            format!("{:.0} dB", middle(&taken, 0.5))
        });
        println!("| {delay_ms:.0} | {} |", taken.join(" | "));
    }
}

/// A long answer with the microphone and the loudspeaker on two clocks (a USB microphone and the computer's own
/// loudspeaker): the first forty seconds against the last ones.
fn long(args: &Args) {
    const TIMES: usize = 5;
    let material = Material::read(&args.sound);
    let mut recognizer = args.asr.as_ref().map(|(program, model)| Recognizer::start(program, model));
    let once = material.played.samples.len();
    let played = material.played.samples.repeat(TIMES);
    let noise = sound::noise(played.len(), NOISE_DB, 7);
    let ours: usize = material
        .played
        .phrases
        .iter()
        .map(|&(from, to)| recognizer.as_mut().map_or(0, |r| words(&r.hear(&played[from..to])).len()))
        .sum();
    let ways = [(100.0, 0.0), (100.0, 50.0), (100.0, -50.0), (100.0, 200.0), (100.0, -200.0), (20.0, -200.0)];
    let kinds = [Kind::Sonora, Kind::Aec3];
    let rooms = [1, 4];
    let cases = ways
        .iter()
        .flat_map(|&way| kinds.map(|kind| (way, kind)))
        .flat_map(|(way, kind)| rooms.map(|room| (way, kind, room)));
    let done = spread(cases.collect(), |((delay_ms, ppm), kind, room)| {
        let way = Way { delay_ms, level_db: -25.0, clipped: 0.01, ppm, jump: None };
        let heard = sound::mix(&[&sound::echo(&played, &material.rooms[room], way), &noise]);
        let out = run(&mut *kind.make(), &played, &heard);
        (heard, out)
    });
    println!("{} s, {ours} words in each forty\n", played.len() / RATE);
    println!("| The echo comes after, ms | Clocks, ppm | By the end, ms | Canceller | Echo taken, dB: first 40 s, last 40 s | Words heard: first, last |");
    println!("|---|---|---|---|---|---|");
    let mut done = done.chunks(rooms.len());
    for (delay_ms, ppm) in ways {
        for kind in kinds {
            let results = done.next().expect("every case is done");
            let mut taken = [0.0; 2];
            let mut count = [0usize; 2];
            for (heard, out) in results {
                for (at, turn) in [0, TIMES - 1].into_iter().enumerate() {
                    // The first three seconds are left out, as in `alone`.
                    let (from, to) = (once * turn + if turn == 0 { RATE * 3 } else { 0 }, once * (turn + 1));
                    taken[at] += (sound::db(sound::power(&heard[from..to])) - sound::db(sound::power(&out[from..to])))
                        / rooms.len() as f64;
                    for &(from, to) in &material.played.phrases {
                        let later = ((delay_ms / 1000.0 + ppm * 1e-6 * (once * turn) as f64 / RATE as f64)
                            * RATE as f64) as usize;
                        let part = &out[once * turn + from + later..(once * turn + to + later).min(out.len())];
                        count[at] += recognizer.as_mut().map_or(0, |r| words(&r.hear(part)).len());
                    }
                }
            }
            let end = delay_ms + ppm * 1e-3 * played.len() as f64 / RATE as f64;
            println!(
                "| {delay_ms:.0} | {ppm:+.0} | {end:.0} | {} | {:.0}, {:.0} | {}, {} |",
                kind.name(),
                taken[0],
                taken[1],
                percent(count[0], ours * rooms.len()),
                percent(count[1], ours * rooms.len())
            );
        }
    }
}

struct Args {
    sound: PathBuf,
    asr: Option<(PathBuf, PathBuf)>,
    out: Option<PathBuf>,
}

/// A row of a table gathered from many cases.
#[derive(Default)]
struct Sums {
    taken: Vec<f64>,
    left: Vec<f64>,
    settled: Vec<f64>,
    words: usize,
    heard: usize,
    phrases: usize,
    wordy: usize,
    /// How long our speech was, and by each rule how often it paused itself and how often it was cut, by no one.
    minutes: f64,
    paused: [usize; 2],
    cut: [usize; 2],
}

fn middle(values: &[f64], share: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted.get(((sorted.len() - 1) as f64 * share).round() as usize).copied().unwrap_or(f64::NAN)
}

fn percent(part: usize, whole: usize) -> String {
    format!("{:.1} %", 100.0 * part as f64 / whole.max(1) as f64)
}

fn alone(args: &Args) {
    let material = Material::read(&args.sound);
    let mut recognizer = args.asr.as_ref().map(|(program, model)| Recognizer::start(program, model));
    let said: Vec<Vec<String>> = material
        .played
        .phrases
        .iter()
        .map(|&(from, to)| {
            recognizer.as_mut().map(|r| words(&r.hear(&material.played.samples[from..to]))).unwrap_or_default()
        })
        .collect();
    println!(
        "played: {} phrases, {} words, {:.0} s\n",
        said.len(),
        said.iter().map(Vec::len).sum::<usize>(),
        material.played.samples.len() as f64 / RATE as f64
    );

    let mut cases = Vec::new();
    // Every value of one thing meets every value of the others equally often: the rooms go round by the place in the
    // grid and the clocks together, not by the clocks alone.
    let mut turn = 0;
    for delay_ms in [20.0, 100.0, 200.0, 300.0] {
        for (loudness, level_db, clipped) in LOUDNESS {
            for (step, ppm) in [0.0, 50.0, 200.0].into_iter().enumerate() {
                for medium in [0, 3] {
                    let room = medium + (turn + step) % 3;
                    for kind in KINDS {
                        let way = Way { delay_ms, level_db, clipped, ppm, jump: None };
                        cases.push(("grid", Case { way, loudness, room, kind }));
                    }
                }
            }
            turn += 1;
        }
    }
    // One thing changed at a time: a clock running behind, a buffer lost in the middle of the answer.
    for room in [1, 4] {
        for (name, ppm, jump) in [
            ("clock -200 ppm", -200.0, None),
            ("+40 ms at 14 s", 50.0, Some((14.0, 40.0))),
            ("-40 ms at 14 s", 50.0, Some((14.0, -40.0))),
        ] {
            for kind in KINDS {
                let way = Way { delay_ms: 100.0, level_db: -30.0, clipped: 0.0, ppm, jump };
                cases.push((name, Case { way, loudness: "middle", room, kind }));
            }
        }
    }
    let left = spread(cases.clone(), |(_, case)| alone_case(&material, case));

    let mut tables: BTreeMap<(usize, String, usize), Sums> = BTreeMap::new();
    let mut cuts = BTreeMap::new();
    for (at, ((set, case), left)) in cases.iter().zip(&left).enumerate() {
        if let (Some(out), true) = (&args.out, at % 40 < KINDS.len()) {
            sound::write(&out.join(format!("alone-{at:03}-{}.wav", case.kind.name().replace(' ', "-"))), &left.sound);
        }
        let mut keys = vec![];
        if *set == "grid" {
            keys.push((0, "all 72".to_string()));
            let order = LOUDNESS.iter().position(|l| l.0 == case.loudness).unwrap_or(0);
            keys.push((1 + order, format!("loudspeaker {}", case.loudness)));
            keys.push((10 + case.way.delay_ms as usize, format!("delay {} ms", case.way.delay_ms)));
            keys.push((1000 + case.way.ppm as usize, format!("clocks {} ppm apart", case.way.ppm)));
            keys.push((2000 + case.room / 3, format!("{} room", if case.room < 3 { "small" } else { "medium" })));
        } else {
            keys.push((3000, set.to_string()));
        }
        let late = (case.way.delay_ms * RATE as f64 / 1000.0) as usize;
        let mut told = Vec::new();
        for (&(from, to), said) in material.played.phrases.iter().zip(&said) {
            let (from, to) = (from, (to + late + RATE * 3 / 10).min(left.sound.len()));
            let count = recognizer.as_mut().map_or(0, |r| words(&r.hear(&left.sound[from..to])).len());
            let (mut paused, mut cut) = ([0; 2], [0; 2]);
            for (rule_at, rule) in RULES.into_iter().enumerate() {
                let mut listens = from;
                while let Some(at) = pause(&left.sound, &left.chances, listens, to, rule) {
                    paused[rule_at] += 1;
                    let text = recognizer.as_mut().map(|r| r.hear(&left.sound[listens..at])).unwrap_or_default();
                    if verdict(&text, &said.join(" ")) == Verdict::Cut {
                        cut[rule_at] += 1;
                        *cuts.entry((case.kind.name(), rule.name(), text)).or_insert(0usize) += 1;
                    }
                    listens = at + ASIDE;
                }
            }
            told.push((count, said.len(), (to - from) as f64 / RATE as f64 / 60.0, paused, cut));
        }
        for (order, name) in keys {
            let kind = KINDS.iter().position(|kind| *kind == case.kind).unwrap_or(0);
            let sums = tables.entry((order, name, kind)).or_default();
            sums.taken.push(left.taken);
            sums.left.push(left.left);
            sums.settled.push(left.settled);
            for (heard, said, minutes, paused, cut) in &told {
                sums.words += said;
                sums.heard += heard;
                sums.phrases += 1;
                sums.wordy += usize::from(*heard > 0);
                sums.minutes += minutes;
                for rule in 0..RULES.len() {
                    sums.paused[rule] += paused[rule];
                    sums.cut[rule] += cut[rule];
                }
            }
        }
    }
    println!("| Case | Canceller | Echo taken, dB: middle (worst tenth) | Left, dB of full scale | Settles, s: slowest tenth | Our words heard | Phrases with any word | A minute of our speech pauses itself, now | … with Silero | … is cut by nobody, now | … with Silero |");
    println!("|---|---|---|---|---|---|---|---|---|---|---|");
    for ((_, name, kind), sums) in &tables {
        println!(
            "| {name} | {} | {:.0} ({:.0}) | {:.0} | {:.1} | {} | {} | {:.1} | {:.1} | {:.2} | {:.2} |",
            KINDS[*kind].name(),
            middle(&sums.taken, 0.5),
            middle(&sums.taken, 0.1),
            middle(&sums.left, 0.5),
            middle(&sums.settled, 0.9),
            percent(sums.heard, sums.words),
            percent(sums.wordy, sums.phrases),
            sums.paused[0] as f64 / sums.minutes,
            sums.paused[1] as f64 / sums.minutes,
            sums.cut[0] as f64 / sums.minutes,
            sums.cut[1] as f64 / sums.minutes,
        );
    }
    println!("\nWords that cut it:");
    for ((kind, rule, text), times) in &cuts {
        if *kind != "none" {
            println!("- {kind}, {rule}: {times} × {text}");
        }
    }
}

const KINDS: [Kind; 4] = [Kind::None, Kind::Sonora, Kind::Aec3, Kind::SonoraTail];
const RULES: [Rule; 2] = [Rule::Now, Rule::Silero];
/// Recognition and the voice take about this long; then the answer goes on and is listened to again.
const ASIDE: usize = RATE * 3 / 10;

/// A piece counts only with this many of Silero's windows of speech in half a second of it, 32 ms each.
const GATES: [usize; 7] = [0, 1, 2, 3, 4, 6, 8];

/// Since 2a50b5d0e a stop is looked for before our own echo: how often a scrap of our answer is one, and whether asking
/// Silero for a voice in the piece keeps it out without losing a person's «stop».
fn stops(args: &Args) {
    let material = Material::read(&args.sound);
    let mut recognizer = args.asr.as_ref().map(|(program, model)| Recognizer::start(program, model));
    let mut cases = Vec::new();
    for delay_ms in [20.0, 100.0, 200.0, 300.0] {
        for (loudness, level_db, clipped) in LOUDNESS {
            for ppm in [0.0, 50.0, 200.0] {
                for medium in [0, 3] {
                    let way = Way { delay_ms, level_db, clipped, ppm, jump: None };
                    cases.push(Case { way, loudness, room: medium + cases.len() % 3, kind: Kind::Sonora });
                }
            }
        }
    }
    let minutes = cases.len() as f64 * material.played.samples.len() as f64 / RATE as f64 / 60.0;
    let left = spread(cases, |case| alone_case(&material, case));
    let ours: String = recognizer.as_mut().map(|r| r.hear(&material.played.samples)).unwrap_or_default();
    let mut told = Vec::new();
    for left in &left {
        for (from, to, voice) in pieces(&left.sound, &left.chances, 0, left.sound.len()) {
            let text = recognizer.as_mut().map(|r| r.hear(&left.sound[from..to])).unwrap_or_default();
            let words = !hushes(&text) && verdict(&text, &ours) == Verdict::Cut;
            told.push((voice, hushes(&text), text, words));
        }
    }
    println!("Only the computer speaks, {minutes:.0} minutes in 72 cases:\n");
    println!("| Windows with speech asked for, of the 16 in half a second | Pieces | … with words | … a stop: the answer is cut | … other words: it is cut |\n|---|---|---|---|---|");
    for gate in GATES {
        let sent: Vec<_> = told.iter().filter(|(voice, ..)| *voice >= gate).collect();
        let (with, stop) = (sent.iter().filter(|t| !t.2.is_empty()).count(), sent.iter().filter(|t| t.1).count());
        println!("| {gate} | {} | {with} | {stop} | {} |", sent.len(), sent.iter().filter(|t| t.3).count());
    }
    let mut cut: BTreeMap<(&str, usize), usize> = BTreeMap::new();
    for (voice, _, text, _) in told.iter().filter(|told| told.1 || told.3) {
        *cut.entry((text, *voice)).or_default() += 1;
    }
    for ((text, voice), times) in cut {
        println!("- {times} × {text} ({voice} windows)");
    }

    let began = material.played.phrases[1].0 + RATE * 3 / 2;
    let noise = sound::noise(material.played.samples.len(), NOISE_DB, 11);
    let mut said = Vec::new();
    for (who, person) in material.people.iter().enumerate() {
        for level in [-24.0, PERSON_DB, -36.0] {
            for (at, loudness) in LOUDNESS.into_iter().enumerate() {
                said.push((sound::at_level(person, level), level, loudness, (who + at) % 6));
            }
        }
    }
    let heard = spread(said, |(person, level, loudness, room)| {
        let played = &material.played.samples;
        let way = Way { delay_ms: 100.0, level_db: loudness.1, clipped: loudness.2, ppm: 50.0, jump: None };
        let mut near = vec![0.0; played.len()];
        near[began..began + person.len()].copy_from_slice(&person);
        let out = run(
            &mut *Kind::Sonora.make(),
            played,
            &sound::mix(&[&near, &sound::echo(played, &material.rooms[room], way), &noise]),
        );
        (level, loudness.0, voiced(&chances(&out), began, began + person.len()))
    });
    println!("\nA person's short «stop» over it, {} times: heard with", heard.len());
    println!("| Windows with speech asked for | all | the person is quieter than the echo | not quieter |\n|---|---|---|---|");
    for gate in GATES {
        let share = |quieter: Option<bool>| {
            let of: Vec<_> = heard
                .iter()
                .filter(|(level, loud, _)| {
                    let echo = LOUDNESS.iter().find(|l| l.0 == *loud).map_or(0.0, |l| l.1);
                    quieter.is_none_or(|quieter| quieter == (*level < echo))
                })
                .collect();
            percent(of.iter().filter(|h| h.2 >= gate).count(), of.len())
        };
        println!("| {gate} | {} | {} | {} |", share(None), share(Some(true)), share(Some(false)));
    }
}

/// Sonora's settings against each other, with no recognizer: the echo left, the false pauses, the cost.
fn tune(args: &Args) {
    let material = Material::read(&args.sound);
    let kinds = [Kind::Sonora, Kind::Aec3, Kind::SonoraLong, Kind::SonoraTail, Kind::SonoraBoth];
    let mut cases = Vec::new();
    for kind in kinds {
        for room in 0..6 {
            for loudness in LOUDNESS {
                let way = Way { delay_ms: 100.0, level_db: loudness.1, clipped: loudness.2, ppm: 50.0, jump: None };
                cases.push(Case { way, loudness: loudness.0, room, kind });
            }
        }
    }
    let left = spread(cases.clone(), |case| alone_case(&material, case));
    for kind in kinds {
        let mine: Vec<(&Case, &Left)> = cases.iter().zip(&left).filter(|(case, _)| case.kind == kind).collect();
        let taken: Vec<f64> = mine.iter().map(|(_, left)| left.taken).collect();
        let bad: Vec<String> = mine
            .iter()
            .filter(|(case, _)| case.loudness == "loud")
            .map(|(_, left)| format!("{:.0}", left.left))
            .collect();
        let count = |rule| {
            let once = |left: &Left| {
                material
                    .played
                    .phrases
                    .iter()
                    .filter(|&&(from, to)| pause(&left.sound, &left.chances, from, to + 1600, rule).is_some())
                    .count()
            };
            mine.iter().map(|(_, left)| once(left)).sum::<usize>()
        };
        println!("{:<36} taken {:.0} ({:.0}), left with a loud loudspeaker by room {}, phrases it pauses itself {} now, {} with Silero, of {}", kind.name(), middle(&taken, 0.5), middle(&taken, 0.1), bad.join(" "), count(Rule::Now), count(Rule::Silero), mine.len() * 4);
    }
}

fn main() {
    let mut given = std::env::args().skip(1);
    let what = given.next().unwrap_or_default();
    let mut named: BTreeMap<String, PathBuf> = BTreeMap::new();
    while let (Some(name), Some(value)) = (given.next(), given.next()) {
        named.insert(name, value.into());
    }
    let args = Args {
        sound: named.remove("--sound").expect("--sound: the folder prepare.sh filled"),
        asr: named.remove("--asr").zip(named.remove("--model")),
        out: named.remove("--out"),
    };
    assert!(named.is_empty(), "not known: {named:?}");
    if args.asr.is_none() {
        eprintln!("no --asr and --model: our own words are NOT counted, their columns say nothing");
    }
    let started = Instant::now();
    match what.as_str() {
        "alone" => alone(&args),
        "over" => over(&args, &KINDS),
        "tune" => tune(&args),
        "plain" => plain(&args),
        "range" => range(&args),
        "long" => long(&args),
        "made" => made(&args),
        "stops" => stops(&args),
        "cost" => cost(&args),
        "trace" => trace(&args),
        _ => panic!("alone, over, plain, range, long, stops, cost, tune, trace or made"),
    }
    eprintln!("{:.0} s", started.elapsed().as_secs_f64());
}
