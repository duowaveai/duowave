//! The hub's card of a folder work (docs/plans/projects-board.md, §8): what it made so far, built of the kit's `rows`
//! from the helper's facts, no model's retelling.
//!
//! - **The rows:** the branch, each changed file with its count («+12 −3»), up to twelve and «Ещё файлов: N», and the
//!   checks («Проверки · 14 прошли»). The lines of code are not in the card: they are in the work's «Журнал».
//! - **`made`:** the branch, kind `branch`, once it is fetched into the folder: «Результаты» list it, a tap opens the
//!   folder work's page.

use serde_json::{json, Value};

use super::folder::FolderTold;
use super::works::{made, Made, Work, WorkCard};
use super::TalkLayer;
use crate::utils::time::now_ms;

/// How many changed files the card names before «и ещё N».
const FILES_SHOWN: usize = 12;

/// The card's rows from the helper's facts: the branch, the files with their counts, the checks.
pub fn rows_of(told: &FolderTold, counts: &[(String, u32, u32)]) -> Vec<Value> {
    let mut rows = Vec::new();
    if !told.branch.is_empty() {
        rows.push(json!({ "text": crate::tr!(works::branch), "value": told.branch }));
    }
    for (file, added, taken) in counts.iter().take(FILES_SHOWN) {
        rows.push(json!({ "text": file, "value": format!("+{added} −{taken}") }));
    }
    if counts.len() > FILES_SHOWN {
        rows.push(json!({ "text": crate::tr!(works::more_files_count, count = counts.len() - FILES_SHOWN) }));
    }
    if !told.checks.is_empty() {
        let passed = told.checks.iter().filter(|check| check.ok).count();
        let failed = told.checks.len() - passed;
        let value = if failed == 0 {
            crate::tr!(works::count_passed, count = passed)
        } else {
            crate::tr!(works::passed_of_total, passed = passed, total = told.checks.len())
        };
        let mut row = json!({ "text": crate::tr!(works::checks), "value": value });
        if failed > 0 {
            row["mark"] = json!("warn");
        }
        rows.push(row);
    } else if told.checks_skipped {
        rows.push(json!({ "text": crate::tr!(works::checks), "value": crate::tr!(works::skipped) }));
    }
    rows
}

/// The card's words for the voice and the search: the branch and how many files changed.
fn spoken_of(told: &FolderTold, counts: &[(String, u32, u32)]) -> String {
    match (told.branch.is_empty(), counts.len()) {
        (true, _) => String::new(),
        (false, 0) => crate::tr!(works::branch_branch, branch = &told.branch),
        (false, files) => crate::tr!(works::branch_branch_files, branch = &told.branch, files = files),
    }
}

impl TalkLayer {
    /// A folder work came back: its card of what it made so far, and its branch among the things it made. Nothing for
    /// a work of no folder, or a branch with nothing in it.
    pub(super) fn folder_made(&self, work: &Work) -> Option<Work> {
        if work.executor != super::folder::FOLDER_EXECUTOR {
            return None;
        }
        let target = work.target.as_deref()?;
        let port = self.folders()?.port()?;
        let told = port.told(target)?;
        if !told.changed || told.branch.is_empty() {
            return None;
        }
        let counts = port.changed_counts(target);
        let rows = rows_of(&told, &counts);
        let spoken = spoken_of(&told, &counts);
        let words = rows
            .iter()
            .filter_map(|row| {
                let text = row.get("text").and_then(Value::as_str)?;
                Some(match row.get("value").and_then(Value::as_str) {
                    Some(value) => format!("{text} {value}"),
                    None => text.to_string(),
                })
            })
            .collect::<Vec<_>>()
            .join("; ");
        let card = WorkCard {
            title: Some(crate::tr!(works::done_so_far)),
            parts: json!({ "rows": rows, "say": spoken }),
            spoken,
            words,
            at: now_ms(),
            ..WorkCard::default()
        };
        self.works.update(&work.id, |work| work.card = Some(card.clone()))?;
        if told.fetched {
            let branch =
                Made { kind: made::BRANCH.into(), id: told.branch.clone(), title: told.branch.clone(), at: now_ms() };
            // Into the course as any made thing (rule 4): `work.made`, kind `branch`.
            if let Some(changed) = self.works.made(&work.id, branch) {
                self.told(&changed, "made");
            }
        }
        self.works.get(&work.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::talk::folder::FolderCheck;

    fn told(checks: Vec<FolderCheck>) -> FolderTold {
        FolderTold {
            folder: "f1".into(),
            agent: "claude-code".into(),
            branch: "duowave/kontakty".into(),
            fetched: true,
            changed: true,
            checks,
            checks_skipped: false,
            usd_micro: None,
            billing: None,
            last: None,
            why: None,
            error: None,
            review: None,
        }
    }

    fn check(ok: bool) -> FolderCheck {
        FolderCheck { command: "npm test".into(), ok, code: Some(if ok { 0 } else { 1 }), ms: 10, tail: String::new() }
    }

    #[test]
    fn a_folder_works_card_names_the_branch_the_files_and_the_checks() {
        let counts = vec![("src/contacts.tsx".to_string(), 12, 3), ("README.md".to_string(), 1, 0)];
        let rows = rows_of(&told(vec![check(true); 14]), &counts);
        assert_eq!(rows[0], json!({ "text": "Ветка", "value": "duowave/kontakty" }));
        assert_eq!(rows[1], json!({ "text": "src/contacts.tsx", "value": "+12 −3" }));
        assert_eq!(rows[3], json!({ "text": "Проверки", "value": "14 прошли" }));
        let failed = rows_of(&told(vec![check(true), check(false)]), &[]);
        assert_eq!(failed[1], json!({ "text": "Проверки", "value": "1 из 2 прошли", "mark": "warn" }));
        let many: Vec<(String, u32, u32)> = (0..15).map(|n| (format!("f{n}.rs"), 1, 1)).collect();
        let rows = rows_of(&told(Vec::new()), &many);
        assert_eq!(rows.len(), 1 + FILES_SHOWN + 1, "the branch, twelve files and «Ещё файлов: 3»");
        assert_eq!(rows[FILES_SHOWN + 1]["text"], "Ещё файлов: 3");
    }
}
