//! A document read into its parts (docs/plans/task-threads.md, section 6): a Word document's headings, paragraphs,
//! lists and tables, an Excel book's sheets by their cells, a table of values (CSV, TSV). The panel draws them so on
//! every system (`read`); the voice and the models get the same parts as text (text.rs).
//!
//! Word and Excel files are zips of XML that a program wrote, so a small reader of tags is enough: what it does not
//! know it passes by, and a file it cannot read says so in words.

use std::collections::HashMap;
use std::io::Read as _;
use std::path::Path;

use serde::Serialize;

use super::text::{FILE_MOST, MOST};

/// A document as the panel draws it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Read {
    Text { text: String, cut: bool },
    Markdown { text: String, cut: bool },
    Document { blocks: Vec<Block>, cut: bool },
    Table { sheets: Vec<Sheet>, cut: bool },
}

/// A part of a Word document.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "is", rename_all = "lowercase")]
pub enum Block {
    /// From 1, the largest.
    Heading {
        level: u8,
        runs: Vec<Run>,
    },
    Paragraph {
        runs: Vec<Run>,
    },
    /// A list's item, its depth from 0; `number` in a numbered list.
    Item {
        level: u8,
        #[serde(skip_serializing_if = "Option::is_none")]
        number: Option<u32>,
        runs: Vec<Run>,
    },
    Table {
        rows: Vec<Vec<String>>,
    },
}

/// Words of one look.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Run {
    pub text: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub bold: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub italic: bool,
}

/// A sheet of a book, or the one of a table of values.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Sheet {
    pub name: String,
    /// Values as people see them, no formulas; the rows are of their own length.
    pub rows: Vec<Vec<String>>,
    /// The number each of them has in the sheet; empty: they go 1, 2, 3…
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub numbers: Vec<u32>,
}

impl Sheet {
    fn new(name: String, rows: Vec<(usize, Vec<String>)>) -> Sheet {
        let told = rows.iter().enumerate().any(|(at, (number, _))| *number != at + 1);
        let (numbers, rows): (Vec<u32>, _) = rows.into_iter().map(|(number, row)| (number as u32, row)).unzip();
        Sheet { name, rows, numbers: if told { numbers } else { Vec::new() } }
    }
}

/// How much of a document goes to the panel.
struct Room {
    letters: usize,
    blocks: usize,
    rows: usize,
    columns: usize,
    sheets: usize,
}

/// An opened one.
const WHOLE: Room = Room { letters: MOST, blocks: 4000, rows: 2000, columns: 60, sheets: 30 };
/// Its small view.
const BEGINNING: Room = Room { letters: 1500, blocks: 14, rows: 14, columns: 8, sheets: 1 };

fn extension(name: &str) -> String {
    name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default()
}

/// A document for the panel, its beginning alone with `head`; why not, in words.
pub fn read(path: &Path, head: bool) -> Result<Read, String> {
    let room = if head { BEGINNING } else { WHOLE };
    let name = path.file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default();
    match extension(&name).as_str() {
        "docx" => {
            sized(path)?;
            let mut blocks = word(path)?;
            Ok(Read::Document { cut: cut_blocks(&mut blocks, &room), blocks })
        }
        "rtf" => {
            let paragraph = |line: &str| Block::Paragraph { runs: vec![Run { text: line.into(), ..Run::default() }] };
            let text = super::text::text_of(path)?;
            let mut blocks: Vec<Block> = text.lines().filter(|line| !line.trim().is_empty()).map(paragraph).collect();
            Ok(Read::Document { cut: cut_blocks(&mut blocks, &room), blocks })
        }
        "xlsx" => {
            sized(path)?;
            let mut sheets = excel(path)?;
            Ok(Read::Table { cut: cut_sheets(&mut sheets, &room), sheets })
        }
        "csv" | "tsv" => {
            let mut sheets = vec![Sheet::new(String::new(), values(&plain(path)?))];
            Ok(Read::Table { cut: cut_sheets(&mut sheets, &room), sheets })
        }
        kind => {
            let text = plain(path)?;
            let cut = text.chars().count() > room.letters;
            let text = if cut { text.chars().take(room.letters).collect() } else { text };
            Ok(if matches!(kind, "md" | "markdown") { Read::Markdown { text, cut } } else { Read::Text { text, cut } })
        }
    }
}

fn sized(path: &Path) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|error| error.to_string())?;
    if meta.len() > FILE_MOST {
        return Err(crate::tr!(plugins::document_is_larger, max = FILE_MOST / 1024 / 1024));
    }
    Ok(())
}

/// A plain text file: UTF-8, else the Russian letters of Windows, as an older program saves a table.
fn plain(path: &Path) -> Result<String, String> {
    sized(path)?;
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    let text = match String::from_utf8(bytes) {
        Ok(text) => text,
        Err(error) => encoding_rs::WINDOWS_1251.decode(error.as_bytes()).0.into_owned(),
    };
    Ok(text.trim_start_matches('\u{feff}').to_string())
}

/// Keeps the blocks that have room; whether some were left out.
fn cut_blocks(blocks: &mut Vec<Block>, room: &Room) -> bool {
    let mut letters = 0;
    let fits = blocks.iter().take(room.blocks).take_while(|block| {
        let before = letters;
        letters += block.letters();
        before < room.letters
    });
    let kept = fits.count();
    let cut = kept < blocks.len();
    blocks.truncate(kept);
    cut
}

/// Keeps the cells that have room; whether some were left out.
fn cut_sheets(sheets: &mut Vec<Sheet>, room: &Room) -> bool {
    let mut cut = sheets.len() > room.sheets;
    sheets.truncate(room.sheets);
    for sheet in sheets {
        cut |= sheet.rows.len() > room.rows || sheet.rows.iter().any(|row| row.len() > room.columns);
        sheet.rows.truncate(room.rows);
        sheet.numbers.truncate(room.rows);
        sheet.rows.iter_mut().for_each(|row| row.truncate(room.columns));
    }
    cut
}

fn words_of(runs: &[Run]) -> String {
    runs.iter().map(|run| run.text.as_str()).collect()
}

impl Block {
    fn letters(&self) -> usize {
        match self {
            Block::Heading { runs, .. } | Block::Paragraph { runs } | Block::Item { runs, .. } => {
                runs.iter().map(|run| run.text.chars().count()).sum()
            }
            Block::Table { rows } => rows.iter().flatten().map(|cell| cell.chars().count()).sum(),
        }
    }

    /// The block as text: a list's item by its number or a dash, a table a row a line.
    pub fn text(&self) -> String {
        match self {
            Block::Heading { runs, .. } | Block::Paragraph { runs } => words_of(runs),
            Block::Item { number: Some(number), runs, .. } => format!("{number}. {}", words_of(runs)),
            Block::Item { runs, .. } => format!("- {}", words_of(runs)),
            Block::Table { rows } => {
                let line = |row: &Vec<String>| {
                    let cells: Vec<String> = row.iter().map(|cell| cell.replace('\n', " ")).collect();
                    cells.join(" | ")
                };
                rows.iter().map(line).collect::<Vec<_>>().join("\n")
            }
        }
    }
}

// ───────── XML ─────────

/// What stands at a place of an XML: a tag with its attributes, its end, the text between.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Piece<'a> {
    Open(&'a str, &'a str),
    /// `<w:tab/>`: opened and closed at once.
    Empty(&'a str, &'a str),
    Close(&'a str),
    Text(&'a str),
}

/// An XML's pieces in their order.
struct Pieces<'a> {
    rest: &'a str,
}

fn pieces(xml: &str) -> Pieces<'_> {
    Pieces { rest: xml }
}

impl<'a> Iterator for Pieces<'a> {
    type Item = Piece<'a>;

    fn next(&mut self) -> Option<Piece<'a>> {
        loop {
            if self.rest.is_empty() {
                return None;
            }
            let Some(inside) = self.rest.strip_prefix('<') else {
                let end = self.rest.find('<').unwrap_or(self.rest.len());
                let text = &self.rest[..end];
                self.rest = &self.rest[end..];
                return Some(Piece::Text(text));
            };
            // What says nothing: the head of the file, a comment.
            if let Some(comment) = inside.strip_prefix("!--") {
                self.rest = comment.find("-->").map_or("", |end| &comment[end + 3..]);
                continue;
            }
            let end = inside.find('>')?;
            let tag = &inside[..end];
            self.rest = &inside[end + 1..];
            if tag.starts_with(['?', '!']) {
                continue;
            }
            if let Some(name) = tag.strip_prefix('/') {
                return Some(Piece::Close(name.trim()));
            }
            let (tag, empty) = tag.strip_suffix('/').map_or((tag, false), |tag| (tag, true));
            let name = tag.split(|c: char| c.is_whitespace()).next().unwrap_or(tag);
            let attributes = &tag[name.len()..];
            return Some(if empty { Piece::Empty(name, attributes) } else { Piece::Open(name, attributes) });
        }
    }
}

/// The value of an attribute among a tag's: `name="value"`.
fn attribute(attributes: &str, name: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let needle = format!("{name}={quote}");
        let found = attributes.match_indices(&needle).find(|(at, _)| {
            // The whole name: `w:val` is not the end of `w:themeVal`.
            attributes[..*at].chars().next_back().is_none_or(char::is_whitespace)
        });
        if let Some((at, _)) = found {
            let from = at + needle.len();
            let to = attributes[from..].find(quote)? + from;
            return Some(unescape(&attributes[from..to]));
        }
    }
    None
}

/// Whether a switch of Word's is on: `<w:b/>`, not `<w:b w:val="0"/>`.
fn on(attributes: &str) -> bool {
    !matches!(attribute(attributes, "w:val").as_deref(), Some("0" | "false" | "off" | "none"))
}

fn unescape(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.find(';').filter(|end| *end <= 10);
        let letter = end.and_then(|end| match &rest[1..end] {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "amp" => Some('&'),
            code => {
                let code = code.strip_prefix('#')?;
                let hex = code.strip_prefix(['x', 'X']);
                hex.map_or_else(|| code.parse().ok(), |hex| u32::from_str_radix(hex, 16).ok()).and_then(char::from_u32)
            }
        });
        match (letter, end) {
            (Some(letter), Some(end)) => {
                out.push(letter);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

type Archive = zip::ZipArchive<std::fs::File>;

fn archive(path: &Path) -> Option<Archive> {
    zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()
}

/// A file of a zip, as text.
fn part(archive: &mut Archive, name: &str) -> Option<String> {
    let mut xml = String::new();
    archive.by_name(name).ok()?.take(FILE_MOST).read_to_string(&mut xml).ok()?;
    Some(xml)
}

// ───────── Word ─────────

/// A Word document's parts.
pub fn word(path: &Path) -> Result<Vec<Block>, String> {
    let mut archive = archive(path).ok_or_else(|| crate::tr!(plugins::word_file_cannot))?;
    let document = part(&mut archive, "word/document.xml").ok_or_else(|| crate::tr!(plugins::word_file_has))?;
    let styles = part(&mut archive, "word/styles.xml").map(|xml| styles(&xml)).unwrap_or_default();
    let lists = part(&mut archive, "word/numbering.xml").map(|xml| lists(&xml)).unwrap_or_default();
    Ok(blocks(&document, &styles, &lists))
}

/// What a paragraph's style says of it.
#[derive(Debug, Clone, Default)]
struct Style {
    heading: Option<u8>,
    list: Option<String>,
    level: Option<u8>,
    based_on: Option<String>,
}

/// The document's styles by their ids: a style's id is in the language of the Word that wrote it, its name of a built-in
/// one is always English.
fn styles(xml: &str) -> HashMap<String, Style> {
    let mut found: HashMap<String, Style> = HashMap::new();
    let mut now: Option<(String, Style)> = None;
    for piece in pieces(xml) {
        match piece {
            Piece::Open("w:style", attributes) => {
                now = attribute(attributes, "w:styleId").map(|id| (id, Style::default()));
            }
            Piece::Close("w:style") => found.extend(now.take()),
            Piece::Empty(name, attributes) | Piece::Open(name, attributes) => {
                let Some((_, style)) = now.as_mut() else { continue };
                let value = || attribute(attributes, "w:val");
                match name {
                    "w:name" => {
                        let name = value().unwrap_or_default().to_lowercase();
                        style.heading = match name.as_str() {
                            "title" => Some(1),
                            "subtitle" => Some(2),
                            _ => name.strip_prefix("heading ").and_then(|level| level.trim().parse().ok()),
                        };
                    }
                    "w:outlineLvl" => style.heading = style.heading.or_else(|| outline(value())),
                    "w:basedOn" => style.based_on = value(),
                    "w:numId" => style.list = value(),
                    "w:ilvl" => style.level = value().and_then(|level| level.parse().ok()),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    found
}

/// An outline level as a heading's: Word counts from 0, and 9 is plain text.
fn outline(level: Option<String>) -> Option<u8> {
    level?.parse::<u8>().ok().filter(|level| *level < 9).map(|level| level + 1)
}

/// The style a paragraph has, with what it takes from those it is based on.
fn style_of(id: &str, styles: &HashMap<String, Style>) -> Style {
    let mut whole = Style::default();
    let mut next = Some(id.to_string());
    for _ in 0..8 {
        let Some(style) = next.as_deref().and_then(|id| styles.get(id)) else { break };
        whole.heading = whole.heading.or(style.heading);
        if whole.list.is_none() {
            (whole.list, whole.level) = (style.list.clone(), whole.level.or(style.level));
        }
        next = style.based_on.clone();
    }
    whole
}

/// The numbered levels of each list, by the list's id: a level not named here has a mark, not a number.
fn lists(xml: &str) -> HashMap<String, Vec<u8>> {
    let mut kinds: HashMap<String, Vec<u8>> = HashMap::new();
    let mut found = HashMap::new();
    let (mut kind, mut level, mut list) = (None::<String>, 0u8, None::<String>);
    for piece in pieces(xml) {
        match piece {
            Piece::Open("w:abstractNum", attributes) => kind = attribute(attributes, "w:abstractNumId"),
            Piece::Close("w:abstractNum") => kind = None,
            Piece::Open("w:lvl", attributes) => {
                level = attribute(attributes, "w:ilvl").and_then(|level| level.parse().ok()).unwrap_or(0);
            }
            Piece::Empty("w:numFmt", attributes) => {
                let marks = matches!(attribute(attributes, "w:val").as_deref(), Some("bullet" | "none") | None);
                if let (Some(kind), false) = (&kind, marks) {
                    kinds.entry(kind.clone()).or_default().push(level);
                }
            }
            Piece::Open("w:num", attributes) => list = attribute(attributes, "w:numId"),
            Piece::Empty("w:abstractNumId", attributes) => {
                if let (Some(list), Some(kind)) = (list.take(), attribute(attributes, "w:val")) {
                    found.insert(list, kinds.get(&kind).cloned().unwrap_or_default());
                }
            }
            _ => {}
        }
    }
    found
}

/// A paragraph being read.
#[derive(Default)]
struct Paragraph {
    runs: Vec<Run>,
    style: Option<String>,
    heading: Option<u8>,
    list: Option<String>,
    level: Option<u8>,
}

impl Paragraph {
    fn say(&mut self, text: &str, bold: bool, italic: bool) {
        match self.runs.last_mut().filter(|last| last.bold == bold && last.italic == italic) {
            Some(last) => last.text.push_str(text),
            None => self.runs.push(Run { text: text.to_string(), bold, italic }),
        }
    }

    /// Its runs with no empty beginning or end; none for an empty one.
    fn trimmed(mut self) -> Option<Paragraph> {
        while self.runs.first().is_some_and(|run| run.text.trim().is_empty()) {
            self.runs.remove(0);
        }
        while self.runs.last().is_some_and(|run| run.text.trim().is_empty()) {
            self.runs.pop();
        }
        let first = self.runs.first_mut()?;
        first.text = first.text.trim_start().to_string();
        let last = self.runs.last_mut()?;
        last.text = last.text.trim_end().to_string();
        Some(self)
    }
}

/// A table being read; one inside a cell is a part of that cell's words.
#[derive(Default)]
struct Grid {
    rows: Vec<Vec<String>>,
    row: Vec<String>,
    cell: Vec<String>,
    /// The columns the cell takes.
    span: usize,
}

/// The document's parts in their order.
fn blocks(xml: &str, styles: &HashMap<String, Style>, lists: &HashMap<String, Vec<u8>>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut tables: Vec<Grid> = Vec::new();
    // The numbers each list has come to, by its level.
    let mut counts: HashMap<String, Vec<u32>> = HashMap::new();
    let (mut in_run, mut in_text, mut bold, mut italic) = (false, false, false, false);
    // What is there twice or is gone: an older copy of a drawing, words moved elsewhere.
    let mut skipped: Option<&str> = None;
    for piece in pieces(xml) {
        if let Some(name) = skipped {
            if piece == Piece::Close(name) {
                skipped = None;
            }
            continue;
        }
        match piece {
            Piece::Open(name @ ("mc:Fallback" | "w:moveFrom"), _) => skipped = Some(name),
            Piece::Open("w:p", _) => paragraphs.push(Paragraph::default()),
            Piece::Close("w:p") => {
                let Some(paragraph) = paragraphs.pop().and_then(Paragraph::trimmed) else { continue };
                match tables.last_mut() {
                    Some(table) => table.cell.push(words_of(&paragraph.runs)),
                    None => out.push(block_of(paragraph, styles, lists, &mut counts)),
                }
            }
            Piece::Open("w:tbl", _) => tables.push(Grid::default()),
            Piece::Close("w:tbl") => {
                let Some(table) = tables.pop().filter(|table| !table.rows.is_empty()) else { continue };
                match tables.last_mut() {
                    Some(outer) => outer.cell.push(Block::Table { rows: table.rows }.text()),
                    None => out.push(Block::Table { rows: table.rows }),
                }
            }
            Piece::Open("w:tc", _) => {
                if let Some(table) = tables.last_mut() {
                    (table.cell, table.span) = (Vec::new(), 1);
                }
            }
            Piece::Close("w:tc") => {
                if let Some(table) = tables.last_mut() {
                    let words = std::mem::take(&mut table.cell).join("\n");
                    table.row.push(words);
                    table.row.extend((1..table.span).map(|_| String::new()));
                }
            }
            Piece::Close("w:tr") => {
                if let Some(table) = tables.last_mut() {
                    let row = std::mem::take(&mut table.row);
                    if row.iter().any(|cell| !cell.is_empty()) {
                        table.rows.push(row);
                    }
                }
            }
            Piece::Open("w:r", _) => (in_run, bold, italic) = (true, false, false),
            Piece::Close("w:r") => in_run = false,
            Piece::Open("w:t", _) => in_text = true,
            Piece::Close("w:t") => in_text = false,
            Piece::Text(text) if in_text => {
                if let Some(paragraph) = paragraphs.last_mut() {
                    paragraph.say(&unescape(text), bold, italic);
                }
            }
            Piece::Open(name, attributes) | Piece::Empty(name, attributes) => {
                let value = || attribute(attributes, "w:val");
                if name == "w:gridSpan" {
                    if let Some(table) = tables.last_mut() {
                        table.span = value().and_then(|span| span.parse().ok()).unwrap_or(1).clamp(1, 60);
                    }
                    continue;
                }
                let Some(paragraph) = paragraphs.last_mut() else { continue };
                match (name, in_run) {
                    ("w:b", true) => bold = on(attributes),
                    ("w:i", true) => italic = on(attributes),
                    ("w:tab", true) => paragraph.say("\t", bold, italic),
                    ("w:br" | "w:cr", true) => paragraph.say("\n", bold, italic),
                    ("w:noBreakHyphen", true) => paragraph.say("-", bold, italic),
                    ("w:pStyle", false) => paragraph.style = value(),
                    ("w:outlineLvl", false) => paragraph.heading = outline(value()),
                    ("w:numId", false) => paragraph.list = value(),
                    ("w:ilvl", false) => paragraph.level = value().and_then(|level| level.parse().ok()),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

fn block_of(
    paragraph: Paragraph,
    styles: &HashMap<String, Style>,
    lists: &HashMap<String, Vec<u8>>,
    counts: &mut HashMap<String, Vec<u32>>,
) -> Block {
    let style = paragraph.style.as_deref().map(|id| style_of(id, styles)).unwrap_or_default();
    let runs = paragraph.runs;
    if let Some(level) = paragraph.heading.or(style.heading) {
        return Block::Heading { level: level.clamp(1, 6), runs };
    }
    // `0` takes a paragraph out of the list its style is in.
    let Some(list) = paragraph.list.or(style.list).filter(|list| list != "0") else {
        return Block::Paragraph { runs };
    };
    let level = paragraph.level.or(style.level).unwrap_or(0).min(8);
    let numbered = lists.get(&list).is_some_and(|levels| levels.contains(&level));
    let number = numbered.then(|| {
        let counted = counts.entry(list).or_default();
        // A step back: the deeper levels begin anew.
        counted.resize(usize::from(level) + 1, 0);
        counted[usize::from(level)] += 1;
        counted[usize::from(level)]
    });
    Block::Item { level, number, runs }
}

// ───────── Excel ─────────

/// An Excel book's sheets that people see, those with something in them. A formula gives its saved value; one empty row
/// is kept between two parts of a sheet.
pub fn excel(path: &Path) -> Result<Vec<Sheet>, String> {
    let mut archive = archive(path).ok_or_else(|| crate::tr!(plugins::excel_file_cannot))?;
    let book = part(&mut archive, "xl/workbook.xml").ok_or_else(|| crate::tr!(plugins::excel_file_cannot))?;
    let shared = part(&mut archive, "xl/sharedStrings.xml").map(|xml| shared_strings(&xml)).unwrap_or_default();
    let shapes = part(&mut archive, "xl/styles.xml").map(|xml| shapes(&xml)).unwrap_or_default();
    let targets = part(&mut archive, "xl/_rels/workbook.xml.rels").map(|xml| relations(&xml)).unwrap_or_default();
    let cells = Cells { shared, shapes, from_1904: from_1904(&book) };
    let mut found = Vec::new();
    let mut letters = 0;
    for (at, (name, relation)) in sheets(&book).into_iter().enumerate() {
        let target = targets
            .get(&relation)
            .map(|target| target.trim_start_matches('/').trim_start_matches("xl/").to_string())
            .unwrap_or_else(|| format!("worksheets/sheet{}.xml", at + 1));
        let Some(xml) = part(&mut archive, &format!("xl/{target}")) else { continue };
        let rows = cells.rows(&xml);
        letters += rows.iter().flat_map(|(_, row)| row).map(|cell| cell.chars().count()).sum::<usize>();
        if !rows.is_empty() {
            found.push(Sheet::new(name, rows));
        }
        // What nobody would look through to its end.
        if letters > 8 * MOST {
            break;
        }
    }
    Ok(found)
}

/// The sheets of a book in their order, the hidden ones left out: the name and the relation that names its file.
fn sheets(book: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for piece in pieces(book) {
        let (Piece::Empty("sheet", attributes) | Piece::Open("sheet", attributes)) = piece else { continue };
        let hidden = attribute(attributes, "state").is_some_and(|state| state != "visible");
        // A hidden one keeps its place in the count of files.
        let name = attribute(attributes, "name").unwrap_or_default();
        found.push((name, attribute(attributes, "r:id").unwrap_or_default(), hidden));
    }
    found.into_iter().filter(|(_, _, hidden)| !hidden).map(|(name, relation, _)| (name, relation)).collect()
}

/// Whether the book counts its days from 1904, as an old one of a Mac does.
fn from_1904(book: &str) -> bool {
    pieces(book).any(|piece| match piece {
        Piece::Empty("workbookPr", attributes) | Piece::Open("workbookPr", attributes) => {
            matches!(attribute(attributes, "date1904").as_deref(), Some("1" | "true"))
        }
        _ => false,
    })
}

/// The relations of a book: the file each names.
fn relations(xml: &str) -> HashMap<String, String> {
    let named = |piece| match piece {
        Piece::Empty("Relationship", attributes) | Piece::Open("Relationship", attributes) => {
            Some((attribute(attributes, "Id")?, attribute(attributes, "Target")?))
        }
        _ => None,
    };
    pieces(xml).filter_map(named).collect()
}

/// The book's shared strings, by their index: the runs of each one after another, without how a word is read aloud.
fn shared_strings(xml: &str) -> Vec<String> {
    let mut found = Vec::new();
    let (mut now, mut in_text, mut spoken) = (String::new(), false, false);
    for piece in pieces(xml) {
        match piece {
            Piece::Open("si", _) => now.clear(),
            Piece::Close("si") => found.push(std::mem::take(&mut now)),
            Piece::Empty("si", _) => found.push(String::new()),
            Piece::Open("rPh", _) => spoken = true,
            Piece::Close("rPh") => spoken = false,
            Piece::Open("t", _) => in_text = !spoken,
            Piece::Close("t") => in_text = false,
            Piece::Text(text) if in_text => now.push_str(&unescape(text)),
            _ => {}
        }
    }
    found
}

/// How a cell's number is shown.
#[derive(Debug, Clone, PartialEq)]
enum Shape {
    Plain,
    /// Of a hundred, with this many digits after the point.
    Percent(usize),
    /// A moment, by its pattern: `dd.mm.yyyy`, `hh:mm`.
    Moment(String),
}

/// The shapes of the book's cells, by the number a cell names in `s`.
fn shapes(xml: &str) -> Vec<Shape> {
    let mut codes: HashMap<u32, String> = HashMap::new();
    let mut found = Vec::new();
    let mut in_cells = false;
    for piece in pieces(xml) {
        match piece {
            Piece::Open("cellXfs", _) => in_cells = true,
            Piece::Close("cellXfs") => in_cells = false,
            Piece::Open(name, attributes) | Piece::Empty(name, attributes) => {
                let id = || attribute(attributes, "numFmtId").and_then(|id| id.parse::<u32>().ok()).unwrap_or(0);
                match name {
                    "numFmt" => {
                        codes.insert(id(), attribute(attributes, "formatCode").unwrap_or_default());
                    }
                    "xf" if in_cells => {
                        let id = id();
                        found.push(codes.get(&id).map_or_else(|| built_in(id), |code| shape_of(code)));
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    found
}

/// The shapes a book names by a number alone. A day is written so that every language reads it one way.
fn built_in(id: u32) -> Shape {
    match id {
        9 => Shape::Percent(0),
        10 => Shape::Percent(2),
        14..=17 => Shape::Moment("yyyy-mm-dd".into()),
        18 | 20 => Shape::Moment("hh:mm".into()),
        19 | 21 | 46 => Shape::Moment("hh:mm:ss".into()),
        22 => Shape::Moment("yyyy-mm-dd hh:mm".into()),
        45 | 47 => Shape::Moment("mm:ss".into()),
        _ => Shape::Plain,
    }
}

/// A shape by its code: its first part, without what is written as it is, colours and spaces of a width.
fn shape_of(code: &str) -> Shape {
    let mut pattern = String::new();
    let mut letters = code.chars();
    while let Some(letter) = letters.next() {
        match letter {
            ';' => break,
            '"' => letters.by_ref().take_while(|next| *next != '"').for_each(drop),
            '[' => letters.by_ref().take_while(|next| *next != ']').for_each(drop),
            '_' | '*' => drop(letters.next()),
            '\\' => pattern.extend(letters.next()),
            other => pattern.extend(other.to_lowercase()),
        }
    }
    if pattern.contains('%') {
        let after = pattern.split_once('.').map_or("", |(_, after)| after);
        return Shape::Percent(after.chars().take_while(|c| matches!(c, '0' | '#')).count());
    }
    let moment = pattern.contains(['d', 'y', 'h', 's']) || (pattern.contains('m') && !pattern.contains(['0', '#']));
    if !moment || pattern.contains("general") {
        return Shape::Plain;
    }
    // Names of months and days are the reader's language's: a day in figures is read by everyone.
    if pattern.contains("mmm") || pattern.contains("ddd") {
        let time = if pattern.contains('h') { " hh:mm" } else { "" };
        return Shape::Moment(format!("yyyy-mm-dd{time}"));
    }
    Shape::Moment(pattern.replace("am/pm", "").replace("a/p", "").trim().to_string())
}

/// What the cells of a book need to be read.
struct Cells {
    shared: Vec<String>,
    shapes: Vec<Shape>,
    from_1904: bool,
}

impl Cells {
    /// A sheet's rows by their columns, each with its number: no empty ones at its ends, one between two parts.
    fn rows(&self, xml: &str) -> Vec<(usize, Vec<String>)> {
        let mut rows: Vec<(usize, Vec<String>)> = Vec::new();
        let mut row: Vec<String> = Vec::new();
        // The last row with something in it, as the sheet counts them.
        let (mut number, mut last) = (0usize, 0usize);
        let mut cell: Option<Cell> = None;
        let mut in_value = false;
        for piece in pieces(xml) {
            match piece {
                Piece::Open("row", attributes) => {
                    row.clear();
                    let named = attribute(attributes, "r").and_then(|at| at.parse().ok());
                    number = named.unwrap_or(number + 1);
                }
                Piece::Empty("row", attributes) => {
                    let named = attribute(attributes, "r").and_then(|at| at.parse().ok());
                    number = named.unwrap_or(number + 1);
                }
                Piece::Close("row") => {
                    let row = std::mem::take(&mut row);
                    if row.iter().all(String::is_empty) {
                        continue;
                    }
                    if !rows.is_empty() && number > last + 1 {
                        rows.push((last + 1, Vec::new()));
                    }
                    last = number;
                    rows.push((number, row));
                }
                Piece::Open("c", attributes) => {
                    cell = Some(Cell {
                        column: attribute(attributes, "r").map_or(row.len(), |place| column(&place)),
                        kind: attribute(attributes, "t").unwrap_or_default(),
                        shape: attribute(attributes, "s").and_then(|shape| shape.parse().ok()).unwrap_or(0),
                        value: String::new(),
                    });
                }
                Piece::Close("c") => {
                    let Some(cell) = cell.take() else { continue };
                    let words = self.words(&cell).replace(['\t', '\n', '\r'], " ").trim().to_string();
                    if !words.is_empty() && cell.column < 16_384 {
                        if row.len() <= cell.column {
                            row.resize(cell.column + 1, String::new());
                        }
                        row[cell.column] = words;
                    }
                }
                // A value, or the words written in the cell itself; a formula is not one.
                Piece::Open("v" | "t", _) => in_value = true,
                Piece::Close("v" | "t") => in_value = false,
                Piece::Text(text) if in_value => {
                    if let Some(cell) = cell.as_mut() {
                        cell.value.push_str(&unescape(text));
                    }
                }
                _ => {}
            }
        }
        rows
    }

    /// A cell's value as people see it.
    fn words(&self, cell: &Cell) -> String {
        let value = cell.value.trim();
        match cell.kind.as_str() {
            "s" => value.parse::<usize>().ok().and_then(|at| self.shared.get(at).cloned()).unwrap_or_default(),
            "b" => if value == "1" { "TRUE" } else { "FALSE" }.to_string(),
            "" | "n" => match value.parse::<f64>() {
                Ok(number) => self.number(number, self.shapes.get(cell.shape).unwrap_or(&Shape::Plain)),
                Err(_) => value.to_string(),
            },
            _ => cell.value.clone(),
        }
    }

    fn number(&self, number: f64, shape: &Shape) -> String {
        match shape {
            Shape::Plain => {
                // 0.1 + 0.2 is 0.3 to people.
                let near = (number * 1e10).round() / 1e10;
                if near.is_finite() && number.abs() < 1e15 { near } else { number }.to_string()
            }
            Shape::Percent(digits) => format!("{:.digits$}%", number * 100.0, digits = (*digits).min(6)),
            Shape::Moment(pattern) => self.moment(number, pattern).unwrap_or_else(|| number.to_string()),
        }
    }

    /// A moment as the book counts it: days since its beginning, the time a part of a day.
    fn moment(&self, number: f64, pattern: &str) -> Option<String> {
        use chrono::{Datelike, Timelike};
        let first = if self.from_1904 { (1904, 1, 1) } else { (1899, 12, 30) };
        let first = chrono::NaiveDate::from_ymd_opt(first.0, first.1, first.2)?.and_hms_opt(0, 0, 0)?;
        if !(0.0..3_000_000.0).contains(&number) {
            return None;
        }
        let at = first.checked_add_signed(chrono::Duration::seconds((number * 86_400.0).round() as i64))?;
        let mut out = String::new();
        let mut rest = pattern;
        // `m` is a month, and minutes after hours or before seconds.
        let mut after_hours = false;
        while let Some(letter) = rest.chars().next() {
            let same = rest.chars().take_while(|next| *next == letter).count();
            let (now, next) = rest.split_at(same * letter.len_utf8());
            let two = |value: u32| if same >= 2 { format!("{value:02}") } else { value.to_string() };
            match letter {
                'y' if same <= 2 => out.push_str(&format!("{:02}", at.year().rem_euclid(100))),
                'y' => out.push_str(&at.year().to_string()),
                'm' if after_hours || next.trim_start_matches([':', '.', ' ']).starts_with('s') => {
                    out.push_str(&two(at.minute()));
                    after_hours = false;
                }
                'm' => out.push_str(&two(at.month())),
                'd' => out.push_str(&two(at.day())),
                'h' => {
                    out.push_str(&two(at.hour()));
                    after_hours = true;
                }
                's' => out.push_str(&two(at.second())),
                _ => out.push_str(now),
            }
            rest = next;
        }
        Some(out)
    }
}

struct Cell {
    column: usize,
    /// `s` a shared string, `b` yes or no, `inlineStr` and `str` words, else a number.
    kind: String,
    shape: usize,
    value: String,
}

/// A cell's column from its reference: `A1` → 0, `C7` → 2, `AA3` → 26.
fn column(reference: &str) -> usize {
    reference
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .take(4)
        .fold(0, |sum, letter| sum * 26 + (letter.to_ascii_uppercase() as usize - 'A' as usize + 1))
        .saturating_sub(1)
}

// ───────── A table of values ─────────

/// The rows of a CSV or a TSV. What parts its values is the first of these signs that its first line has outside quotes:
/// a table saved where a comma is in numbers is parted by `;`.
fn values(text: &str) -> Vec<(usize, Vec<String>)> {
    let first = text.lines().next().unwrap_or_default();
    // Every second piece between quotes is a value's own words.
    let has = |sign: &char| first.split('"').step_by(2).any(|outside| outside.contains(*sign));
    rows_by(text, ['\t', ';', ',', '|'].into_iter().find(has).unwrap_or(','))
}

/// A value in quotes keeps signs and line ends, `""` in it is one quote. An empty row is left out and counted.
fn rows_by(text: &str, sign: char) -> Vec<(usize, Vec<String>)> {
    let (mut rows, mut number) = (Vec::new(), 0);
    let (mut row, mut value, mut quoted) = (Vec::new(), String::new(), false);
    let mut letters = text.chars().peekable();
    let mut end = |row: &mut Vec<String>, value: &mut String| {
        row.push(value.trim().to_string());
        value.clear();
        let row = std::mem::take(row);
        number += 1;
        if row.iter().any(|value| !value.is_empty()) {
            rows.push((number, row));
        }
    };
    while let Some(letter) = letters.next() {
        match letter {
            '"' if quoted && letters.peek() == Some(&'"') => value.extend(letters.next()),
            '"' if quoted => quoted = false,
            '"' if value.trim().is_empty() => {
                value.clear();
                quoted = true;
            }
            '\n' if !quoted => end(&mut row, &mut value),
            '\r' if !quoted => {}
            other if other == sign && !quoted => {
                row.push(value.trim().to_string());
                value.clear();
            }
            other => value.push(other),
        }
    }
    end(&mut row, &mut value);
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zipped(name: &str, parts: &[(&str, &str)]) -> (std::path::PathBuf, tempfile::TempDir) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for (name, xml) in parts {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut zip, xml.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        (path, dir)
    }

    fn run(text: &str) -> Vec<Run> {
        vec![Run { text: text.into(), ..Run::default() }]
    }

    #[test]
    fn a_word_document_is_its_headings_lists_and_tables() {
        // A Russian Word names the style of a heading «1».
        let styles = r#"<w:styles>
            <w:style w:type="paragraph" w:styleId="1"><w:name w:val="heading 1"/><w:basedOn w:val="a"/></w:style>
            <w:style w:type="paragraph" w:styleId="own"><w:name w:val="Мой"/><w:basedOn w:val="1"/></w:style>
            <w:style w:type="paragraph" w:styleId="a0"><w:name w:val="List Bullet"/><w:pPr><w:numPr><w:numId w:val="7"/></w:numPr></w:pPr></w:style>
        </w:styles>"#;
        let numbering = r#"<w:numbering>
            <w:abstractNum w:abstractNumId="0"><w:lvl w:ilvl="0"><w:numFmt w:val="decimal"/></w:lvl><w:lvl w:ilvl="1"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum>
            <w:abstractNum w:abstractNumId="1"><w:lvl w:ilvl="0"><w:numFmt w:val="bullet"/></w:lvl></w:abstractNum>
            <w:num w:numId="3"><w:abstractNumId w:val="0"/></w:num><w:num w:numId="7"><w:abstractNumId w:val="1"/></w:num>
        </w:numbering>"#;
        let item = |list: u8, level: u8, text: &str| {
            format!(
                r#"<w:p><w:pPr><w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{list}"/></w:numPr><w:tabs><w:tab w:val="left"/></w:tabs></w:pPr><w:r><w:t>{text}</w:t></w:r></w:p>"#
            )
        };
        let document = [
            r#"<?xml version="1.0"?><w:document><w:body>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="1"/></w:pPr><w:r><w:t>Поездка</w:t></w:r></w:p>"#,
            r#"<w:p><w:pPr><w:pStyle w:val="own"/></w:pPr><w:r><w:t>Дни</w:t></w:r></w:p>"#,
            r#"<w:p><w:r><w:t xml:space="preserve">Берём </w:t></w:r><w:r><w:rPr><w:b/><w:i w:val="0"/></w:rPr><w:t>паспорт</w:t></w:r><w:r><w:t> &amp; билеты</w:t></w:r></w:p>"#,
            &item(3, 0, "Белен"),
            &item(3, 1, "Башня"),
            &item(3, 0, "Алфама"),
            r#"<w:p><w:pPr><w:pStyle w:val="a0"/></w:pPr><w:r><w:t>Крем</w:t></w:r></w:p>"#,
            r#"<w:p/><w:p><w:r><w:t> </w:t></w:r></w:p>"#,
            r#"<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Музей</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Цена</w:t></w:r></w:p></w:tc></w:tr>"#,
            r#"<w:tr><w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:r><w:t>Плитка</w:t></w:r></w:p><w:p><w:r><w:t>6 €</w:t></w:r></w:p></w:tc></w:tr></w:tbl>"#,
            r#"<mc:AlternateContent><mc:Fallback><w:p><w:r><w:t>дважды</w:t></w:r></w:p></mc:Fallback></mc:AlternateContent>"#,
            r#"</w:body></w:document>"#,
        ]
        .concat();
        let parts =
            [("word/document.xml", document.as_str()), ("word/styles.xml", styles), ("word/numbering.xml", numbering)];
        let (path, _dir) = zipped("поездка.docx", &parts);
        let blocks = word(&path).unwrap();
        let mixed = vec![
            Run { text: "Берём ".into(), ..Run::default() },
            Run { text: "паспорт".into(), bold: true, italic: false },
            Run { text: " & билеты".into(), ..Run::default() },
        ];
        let rows = [["Музей", "Цена"], ["Плитка\n6 €", ""]];
        assert_eq!(
            blocks,
            [
                Block::Heading { level: 1, runs: run("Поездка") },
                Block::Heading { level: 1, runs: run("Дни") },
                Block::Paragraph { runs: mixed },
                Block::Item { level: 0, number: Some(1), runs: run("Белен") },
                Block::Item { level: 1, number: None, runs: run("Башня") },
                Block::Item { level: 0, number: Some(2), runs: run("Алфама") },
                Block::Item { level: 0, number: None, runs: run("Крем") },
                Block::Table {
                    rows: rows.iter().map(|row| row.iter().map(|cell| cell.to_string()).collect()).collect()
                },
            ]
        );
        let Read::Document { blocks, cut } = read(&path, true).unwrap() else { panic!("a document") };
        assert!(!cut && blocks.len() == 8);
        let words: Vec<String> = blocks.iter().map(Block::text).collect();
        assert_eq!(words[3..], ["1. Белен", "- Башня", "2. Алфама", "- Крем", "Музей | Цена\nПлитка 6 € | "]);
    }

    #[test]
    fn an_excel_book_shows_its_days_parts_and_numbers_as_people_see_them() {
        let book = r#"<workbook><workbookPr/><sheets><sheet name="Служебный" state="hidden" r:id="rId9"/><sheet name="Смета" r:id="rId1"/></sheets></workbook>"#;
        let relations = r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId9" Target="worksheets/sheet9.xml"/></Relationships>"#;
        let styles = r##"<styleSheet><numFmts><numFmt numFmtId="164" formatCode="dd\.mm\.yyyy"/><numFmt numFmtId="165" formatCode="#,##0.00\ &quot;руб. в мес&quot;"/><numFmt numFmtId="166" formatCode="[$-419]d mmmm yyyy;@"/></numFmts>
            <cellStyleXfs><xf numFmtId="14"/></cellStyleXfs>
            <cellXfs><xf numFmtId="0"/><xf numFmtId="164"/><xf numFmtId="10"/><xf numFmtId="22"/><xf numFmtId="165"/><xf numFmtId="166"/></cellXfs></styleSheet>"##;
        let sheet = r#"<worksheet><sheetData>
            <row r="1"><c r="A1" s="1"><v>46378</v></c><c r="B1" s="2"><v>0.125</v></c><c r="C1" s="3"><v>46378.75</v></c></row>
            <row r="4"><c r="A4"><v>0.30000000000000004</v></c><c r="B4" s="4"><v>1200.5</v></c><c r="C4" s="5"><v>46378</v></c><c r="D4" t="str"><f>A1&amp;"x"</f><v>да</v></c></row>
        </sheetData></worksheet>"#;
        let parts = [
            ("xl/workbook.xml", book),
            ("xl/_rels/workbook.xml.rels", relations),
            ("xl/styles.xml", styles),
            ("xl/worksheets/sheet1.xml", sheet),
            ("xl/worksheets/sheet9.xml", sheet),
        ];
        let (path, _dir) = zipped("смета.xlsx", &parts);
        let sheets = excel(&path).unwrap();
        assert_eq!(sheets.len(), 1, "a hidden sheet is not shown");
        assert_eq!(sheets[0].name, "Смета");
        assert_eq!(sheets[0].rows[0], ["22.12.2026", "12.50%", "2026-12-22 18:00"]);
        assert!(sheets[0].rows[1].is_empty(), "one empty row for the gap");
        assert_eq!(sheets[0].rows[2], ["0.3", "1200.5", "2026-12-22", "да"]);
        assert_eq!(sheets[0].numbers, [1, 2, 4], "a row keeps the number it has in the sheet");
        assert!(read(&path, true).is_ok_and(|read| matches!(read, Read::Table { cut: false, .. })));
        assert_eq!((column("A1"), column("C7"), column("AA3")), (0, 2, 26));
    }

    #[test]
    fn a_table_of_values_is_parted_by_its_own_sign() {
        let values = |text: &str| Sheet::new(String::new(), values(text)).rows;
        assert_eq!(values("Товар;Цена\nПлитка;1 200,50\n\n"), [["Товар", "Цена"], ["Плитка", "1 200,50"]]);
        let quoted = "name,note\r\n\"Porto, day 1\",\"say \"\"hi\"\"\nthere\"\r\n";
        assert_eq!(values(quoted), [["name", "note"], ["Porto, day 1", "say \"hi\"\nthere"]]);
        assert_eq!(values("a\tb\n1\t2"), [["a", "b"], ["1", "2"]]);
        assert_eq!(values("одна колонка\nвторая строка").len(), 2);
        // An empty row between two is not shown, and the ones after it keep their numbers.
        let gap = Sheet::new(String::new(), super::values("a,b\n\n1,2"));
        assert_eq!((gap.rows.len(), gap.numbers), (2, vec![1, 3]));
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("старая.csv");
        std::fs::write(&path, encoding_rs::WINDOWS_1251.encode("Город;Дней\nПрага;3").0).unwrap();
        let Read::Table { sheets, .. } = read(&path, false).unwrap() else { panic!("a table") };
        assert_eq!(sheets[0].rows[1], ["Прага", "3"]);
    }

    #[test]
    fn a_long_document_is_cut_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().join("a.md");
        std::fs::write(&text, "слово ".repeat(1000)).unwrap();
        let Read::Markdown { text: beginning, cut } = read(&text, true).unwrap() else { panic!("a markdown") };
        assert!(cut && beginning.chars().count() == BEGINNING.letters);
        let Read::Markdown { cut, .. } = read(&text, false).unwrap() else { panic!("a markdown") };
        assert!(!cut);
        let table = dir.path().join("b.csv");
        std::fs::write(&table, "1,2,3,4,5,6,7,8,9,10\n".repeat(40)).unwrap();
        let Read::Table { sheets, cut } = read(&table, true).unwrap() else { panic!("a table") };
        assert!(cut && sheets[0].rows.len() == BEGINNING.rows && sheets[0].rows[0].len() == BEGINNING.columns);
    }

    #[test]
    fn a_broken_file_says_so_in_words() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.docx", "a.xlsx"] {
            let path = dir.path().join(name);
            std::fs::write(&path, "not a zip").unwrap();
            assert!(read(&path, false).is_err_and(|why| !why.is_empty()), "{name}");
        }
        assert_eq!(unescape("&#1055;&#x43E; &amp;lt; &unknown; &"), "По &lt; &unknown; &");
    }
}
