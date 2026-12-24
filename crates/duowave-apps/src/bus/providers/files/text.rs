//! A document's text for «прочитай этот файл» (docs/plans/shared-folders.md, «Новые умения папки»): plain text and
//! Markdown as they are, RTF without its control words, a Word document by its paragraphs, an Excel book by its sheets,
//! a row a line and its cells by tabs (both read by document.rs), a PDF by its text layer — a scan has none, and says so.
//! An old `.xls` is not read. The text comes by parts, a paragraph never cut where it can be helped, so the voice reads on
//! with «дальше».
use std::path::Path;

use super::document;

/// A part of the text at most, in letters.
pub const PART: usize = 4_000;
/// The text taken of one document at most, in letters (256 KB of Russian is about this).
pub const MOST: usize = 128 * 1024;
/// A document read at most, in bytes.
pub const FILE_MOST: u64 = 32 * 1024 * 1024;

/// The kinds of documents whose text is read.
pub fn readable(name: &str) -> bool {
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_ascii_lowercase()).unwrap_or_default();
    let plain = matches!(extension.as_str(), "txt" | "md" | "markdown" | "csv" | "log" | "json");
    plain || matches!(extension.as_str(), "rtf" | "docx" | "xlsx" | "pdf" | "html" | "htm")
}

/// The document's text, as people read it.
pub fn text_of(path: &Path) -> Result<String, String> {
    let meta = std::fs::metadata(path).map_err(|error| error.to_string())?;
    if meta.len() > FILE_MOST {
        return Err(crate::tr!(plugins::document_is_larger, max = FILE_MOST / 1024 / 1024));
    }
    let name = path.file_name().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    let extension = name.rsplit_once('.').map(|(_, extension)| extension.to_string()).unwrap_or_default();
    let text = match extension.as_str() {
        "docx" => docx(path)?,
        "xlsx" => xlsx(path)?,
        "xls" => return Err(crate::tr!(plugins::old_excel_format)),
        "pdf" => pdf(path)?,
        "rtf" => rtf(&String::from_utf8_lossy(&std::fs::read(path).map_err(|error| error.to_string())?)),
        "html" | "htm" => {
            text_of_html(&String::from_utf8_lossy(&std::fs::read(path).map_err(|error| error.to_string())?))
        }
        _ if readable(&name) => String::from_utf8_lossy(&std::fs::read(path).map_err(|error| error.to_string())?)
            .trim_start_matches('\u{feff}')
            .to_string(),
        _ => return Err(crate::tr!(plugins::this_is_not_document)),
    };
    // A sheet's cells keep their tabs; any other text is tidied.
    let text = if extension == "xlsx" { text.trim().to_string() } else { tidy(&text) };
    if text.trim().is_empty() {
        return Err(if extension == "pdf" {
            crate::tr!(plugins::this_pdf_has)
        } else {
            crate::tr!(plugins::document_is_empty)
        });
    }
    Ok(text.chars().take(MOST).collect())
}

/// Paragraphs kept, runs of spaces and empty lines made one.
fn tidy(text: &str) -> String {
    let mut out = Vec::new();
    let mut empty = 0;
    for line in text.lines() {
        let line = line.split_whitespace().collect::<Vec<_>>().join(" ");
        if line.is_empty() {
            empty += 1;
            if empty == 1 && !out.is_empty() {
                out.push(String::new());
            }
            continue;
        }
        empty = 0;
        out.push(line);
    }
    out.join("\n").trim().to_string()
}

/// A Word document: a heading, a paragraph, a list's item, a table's row a line each.
fn docx(path: &Path) -> Result<String, String> {
    let blocks = document::word(path)?;
    Ok(blocks.iter().map(document::Block::text).collect::<Vec<_>>().join("\n"))
}

/// An Excel book: each sheet under its name, a row a line, its cells by tabs.
fn xlsx(path: &Path) -> Result<String, String> {
    let sheets = document::excel(path)?;
    let text = |sheet: &document::Sheet| {
        let rows: Vec<String> = sheet.rows.iter().filter(|row| !row.is_empty()).map(|row| row.join("\t")).collect();
        format!("{}:\n{}\n\n", sheet.name, rows.join("\n"))
    };
    Ok(sheets.iter().map(text).collect())
}

/// A PDF's text layer, page after page.
fn pdf(path: &Path) -> Result<String, String> {
    let document = lopdf::Document::load(path).map_err(|_| crate::tr!(plugins::pdf_cannot_be))?;
    if document.is_encrypted() {
        return Err(crate::tr!(plugins::pdf_is_password));
    }
    let pages: Vec<u32> = document.get_pages().keys().copied().collect();
    let mut out = String::new();
    for page in pages {
        if let Ok(text) = document.extract_text(&[page]) {
            out.push_str(&text);
            out.push('\n');
        }
        if out.chars().count() > MOST {
            break;
        }
    }
    Ok(out)
}

/// RTF without its groups' control words and the hidden ones (fonts, colours, styles, pictures).
fn rtf(source: &str) -> String {
    const HIDDEN: &[&str] = &["fonttbl", "colortbl", "stylesheet", "info", "pict", "header", "footer", "*"];
    let mut out = String::new();
    let mut depth_hidden: Vec<bool> = vec![false];
    let mut chars = source.chars().peekable();
    while let Some(c) = chars.next() {
        let hidden = *depth_hidden.last().unwrap_or(&false);
        match c {
            '{' => depth_hidden.push(hidden),
            '}' => {
                depth_hidden.pop();
                if depth_hidden.is_empty() {
                    depth_hidden.push(false);
                }
            }
            '\\' => {
                let mut word = String::new();
                while let Some(&next) = chars.peek() {
                    if next.is_ascii_alphabetic() {
                        word.push(next);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if word.is_empty() {
                    match chars.next() {
                        Some('\'') => {
                            let hex: String = chars.by_ref().take(2).collect();
                            if let (false, Ok(byte)) = (hidden, u8::from_str_radix(&hex, 16)) {
                                // Windows-1251, the usual code page of a Russian RTF.
                                let bytes = [byte];
                                let (decoded, _, _) = encoding_rs::WINDOWS_1251.decode(&bytes);
                                out.push_str(&decoded);
                            }
                        }
                        Some('*') => {
                            if let Some(last) = depth_hidden.last_mut() {
                                *last = true;
                            }
                        }
                        Some(other) if !hidden && "\\{}".contains(other) => out.push(other),
                        _ => {}
                    }
                    continue;
                }
                let mut number = String::new();
                while let Some(&next) = chars.peek() {
                    if next == '-' || next.is_ascii_digit() {
                        number.push(next);
                        chars.next();
                    } else {
                        break;
                    }
                }
                if chars.peek() == Some(&' ') {
                    chars.next();
                }
                if HIDDEN.contains(&word.as_str()) {
                    if let Some(last) = depth_hidden.last_mut() {
                        *last = true;
                    }
                    continue;
                }
                if hidden {
                    continue;
                }
                match word.as_str() {
                    "par" | "line" => out.push('\n'),
                    "tab" => out.push('\t'),
                    "u" => {
                        if let Some(letter) = number.parse::<i32>().ok().and_then(|code| {
                            char::from_u32(if code < 0 { (code + 65_536) as u32 } else { code as u32 })
                        }) {
                            out.push(letter);
                            // The fallback letter after \uN.
                            if chars.peek().is_some_and(|next| *next != '\\' && *next != '{' && *next != '}') {
                                chars.next();
                            }
                        }
                    }
                    _ => {}
                }
            }
            '\r' | '\n' => {}
            other if !hidden => out.push(other),
            _ => {}
        }
    }
    out
}

/// A page's or a message's text: the tags taken away, line breaks where blocks end, the common entities read.
pub fn text_of_html(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        text.push_str(&rest[..open]);
        let Some(close) = rest[open..].find('>') else {
            rest = "";
            break;
        };
        let tag = rest[open + 1..open + close].trim_start_matches('/').to_ascii_lowercase();
        let name: String = tag.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        if matches!(name.as_str(), "br" | "p" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6") {
            text.push('\n');
        }
        let after = &rest[open + close + 1..];
        rest = if matches!(name.as_str(), "script" | "style") && !rest[open + 1..].starts_with('/') {
            after.find(&format!("</{name}")).map(|end| &after[end..]).unwrap_or("")
        } else {
            after
        };
    }
    text.push_str(rest);
    let text = text
        .replace("&nbsp;", " ")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&");
    let lines: Vec<String> = text
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect();
    lines.join("\n")
}

/// The `part`-th part of the text (from 0) and how many there are: about `PART` letters each, cut at a paragraph's
/// end, else at a sentence's, else at a space.
pub fn part(text: &str, part: usize) -> (String, usize) {
    let mut parts = Vec::new();
    let mut rest: &str = text;
    while !rest.is_empty() {
        let limit = rest.char_indices().nth(PART).map(|(at, _)| at).unwrap_or(rest.len());
        if limit == rest.len() {
            parts.push(rest);
            break;
        }
        let window = &rest[..limit];
        let cut = window
            .rfind("\n")
            .filter(|at| *at > limit / 2)
            .or_else(|| window.rfind(". ").filter(|at| *at > limit / 2).map(|at| at + 1))
            .or_else(|| window.rfind(' '))
            .unwrap_or(limit);
        let cut = cut.max(1);
        parts.push(rest[..cut].trim_end());
        rest = rest[cut..].trim_start();
    }
    let count = parts.len().max(1);
    (parts.get(part).map(|part| part.to_string()).unwrap_or_default(), count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_document_reads_by_its_paragraphs() {
        let xml = r#"<w:document><w:body><w:p><w:r><w:t>Борщ</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">Свёкла, </w:t></w:r><w:r><w:t>капуста &amp; лук</w:t></w:r></w:p></w:body></w:document>"#;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("рецепт.docx");
        {
            let file = std::fs::File::create(&path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            zip.start_file("word/document.xml", zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut zip, xml.as_bytes()).unwrap();
            zip.finish().unwrap();
        }
        assert_eq!(text_of(&path).unwrap(), "Борщ\nСвёкла, капуста & лук");
    }

    #[test]
    fn an_excel_book_reads_by_its_sheets_rows_and_cells() {
        let workbook = r#"<workbook><sheets><sheet name="Смета" sheetId="1" r:id="rId1"/><sheet name="Итог &amp; план" sheetId="2" r:id="rId2"/></sheets></workbook>"#;
        let rels = r#"<Relationships><Relationship Id="rId2" Type="x" Target="worksheets/sheet2.xml"/><Relationship Id="rId1" Type="x" Target="/xl/worksheets/sheet1.xml"/></Relationships>"#;
        let shared = r#"<sst><si><t>Плитка</t></si><si><r><t xml:space="preserve">Клей </t></r><r><t>&amp; затирка</t></r></si></sst>"#;
        let first = r#"<worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1"><v>1200</v></c></row><row r="2"/><row r="3"><c r="A3" t="s"><v>1</v></c><c r="B3"><f>SUM(C1)</f><v>1200</v></c><c r="D3" t="b"><v>1</v></c></row></sheetData></worksheet>"#;
        let second = r#"<worksheet><sheetData><row r="1"><c r="B1" t="inlineStr"><is><t>всего</t></is></c></row></sheetData></worksheet>"#;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("смета.xlsx");
        {
            let file = std::fs::File::create(&path).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            for (name, xml) in [
                ("xl/workbook.xml", workbook),
                ("xl/_rels/workbook.xml.rels", rels),
                ("xl/sharedStrings.xml", shared),
                ("xl/worksheets/sheet1.xml", first),
                ("xl/worksheets/sheet2.xml", second),
            ] {
                zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
                std::io::Write::write_all(&mut zip, xml.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        }
        assert!(readable("смета.xlsx"));
        assert_eq!(
            text_of(&path).unwrap(),
            "Смета:\nПлитка\t\t1200\nКлей & затирка\t1200\t\tTRUE\n\nИтог & план:\n\tвсего"
        );
        let old = dir.path().join("старое.xls");
        std::fs::write(&old, b"\xd0\xcf").unwrap();
        assert_eq!(text_of(&old).unwrap_err(), "старый формат Excel: сохраните его как .xlsx или CSV");
    }

    #[test]
    fn rtf_loses_its_control_words_and_keeps_the_letters() {
        let source = r"{\rtf1\ansi\ansicpg1251{\fonttbl{\f0 Arial;}}\f0\fs24 \'c1\'ee\'f0\'f9\par \u1089?\u1074?\u1105?\u1082?\u1083?\u1072?}";
        assert_eq!(tidy(&rtf(source)), "Борщ\nсвёкла");
    }

    #[test]
    fn a_page_reads_as_text() {
        let html = "<html><head><style>p{}</style></head><body><h1>Plan</h1><p>One &amp; two</p><div>Three<br>Four</div></body></html>";
        assert_eq!(text_of_html(html), "Plan\nOne & two\nThree\nFour");
    }

    #[test]
    fn plain_text_and_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.md"), "\u{feff}# Блины\n\n\n\nДва  яйца").unwrap();
        assert_eq!(text_of(&dir.path().join("a.md")).unwrap(), "# Блины\n\nДва яйца");
        std::fs::write(dir.path().join("a.jpg"), "x").unwrap();
        assert!(text_of(&dir.path().join("a.jpg")).is_err());
        assert!(readable("Отчёт.PDF") && !readable("фото.jpg"));
    }

    #[test]
    fn a_pdf_gives_its_text_layer() {
        use lopdf::content::{Content, Operation};
        use lopdf::{dictionary, Object, Stream};
        let mut doc = lopdf::Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let font_id = doc.add_object(dictionary! {
            "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Courier",
        });
        let resources_id = doc.add_object(dictionary! { "Font" => dictionary! { "F1" => font_id } });
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 24.into()]),
                Operation::new("Td", vec![100.into(), 600.into()]),
                Operation::new("Tj", vec![Object::string_literal("Hello from the PDF")]),
                Operation::new("ET", vec![]),
            ],
        };
        let content_id = doc.add_object(Stream::new(dictionary! {}, content.encode().unwrap()));
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages_id, "Contents" => content_id,
        });
        doc.objects.insert(
            pages_id,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page_id.into()], "Count" => 1,
                "Resources" => resources_id, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
            }),
        );
        let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog_id);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("отчёт.pdf");
        doc.save(&path).unwrap();
        assert!(text_of(&path).unwrap().contains("Hello from the PDF"));
    }

    #[test]
    fn parts_are_cut_at_paragraphs() {
        let paragraph = "Слово ".repeat(500);
        let text = format!("{}\n{}\n{}", paragraph.trim(), paragraph.trim(), paragraph.trim());
        let (first, count) = part(&text, 0);
        assert!(count >= 2, "{count}");
        assert!(first.chars().count() <= PART);
        assert!(first.ends_with("Слово"));
        let (last, _) = part(&text, count - 1);
        assert!(!last.is_empty());
        assert_eq!(part(&text, count).0, "");
        assert_eq!(part("коротко", 0), ("коротко".to_string(), 1));
    }
}
