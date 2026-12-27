//! The recognizer: a worker process of a DuoWave program on this computer (`--asr-worker`, the protocol of
//! crates/duowave-hearing/src/local/protocol.rs). It talks through its stdin and stdout only: no running app is touched.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

pub struct Recognizer {
    child: Child,
    input: Option<ChildStdin>,
    output: ChildStdout,
}

impl Recognizer {
    pub fn start(program: &Path, model: &Path) -> Recognizer {
        let mut child = Command::new(program)
            .arg("--asr-worker")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("the worker starts");
        let (input, output) = (child.stdin.take(), child.stdout.take().expect("its stdout"));
        let mut recognizer = Recognizer { child, input, output };
        let loaded = recognizer.ask(&json!({ "type": "load", "path": model }), &[]);
        assert_eq!(loaded["type"], "loaded", "the model does not load: {loaded}");
        recognizer
    }

    pub fn hear(&mut self, sound: &[f32]) -> String {
        let answer = self.ask(&json!({ "type": "run", "language": "ru" }), sound);
        assert_eq!(answer["type"], "text", "the worker did not hear: {answer}");
        answer["text"].as_str().unwrap_or_default().to_string()
    }

    fn ask(&mut self, message: &Value, sound: &[f32]) -> Value {
        let text = serde_json::to_vec(message).expect("json");
        let sound: Vec<u8> = sound.iter().flat_map(|s| s.to_le_bytes()).collect();
        let input = self.input.as_mut().expect("the worker's stdin");
        for part in [text, sound] {
            input.write_all(&(part.len() as u32).to_le_bytes()).expect("the worker listens");
            input.write_all(&part).expect("the worker listens");
        }
        input.flush().expect("the worker listens");
        let answer = self.section();
        self.section();
        serde_json::from_slice(&answer).expect("json")
    }

    fn section(&mut self) -> Vec<u8> {
        let mut len = [0u8; 4];
        self.output.read_exact(&mut len).expect("the worker answers");
        let mut part = vec![0u8; u32::from_le_bytes(len) as usize];
        self.output.read_exact(&mut part).expect("the worker answers");
        part
    }
}

impl Drop for Recognizer {
    fn drop(&mut self) {
        // Its stdin closed, the worker ends by itself.
        self.input = None;
        let _ = self.child.wait();
    }
}

/// The words of a text as they are compared: lower case, letters and digits only.
pub fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(|word| word.to_lowercase().replace('\u{451}', "\u{435}"))
        .collect()
}

/// Which words of `heard` are words of `said`, in order (the longest common run): a mark for each of `heard`.
pub fn shared(heard: &[String], said: &[String]) -> Vec<bool> {
    let width = said.len() + 1;
    let mut table = vec![0u32; (heard.len() + 1) * width];
    for i in (0..heard.len()).rev() {
        for j in (0..said.len()).rev() {
            table[i * width + j] = if heard[i] == said[j] {
                table[(i + 1) * width + j + 1] + 1
            } else {
                table[(i + 1) * width + j].max(table[i * width + j + 1])
            };
        }
    }
    let mut marks = vec![false; heard.len()];
    let (mut i, mut j) = (0, 0);
    while i < heard.len() && j < said.len() {
        if heard[i] == said[j] {
            marks[i] = true;
            (i, j) = (i + 1, j + 1);
        } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    marks
}
