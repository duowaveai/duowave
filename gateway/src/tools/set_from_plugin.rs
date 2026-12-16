//! `duowave set-from-plugin <plugin folder> <out folder> --id p-<12 hex> [--cards cards.json] [--repo owner/name
//! --path folder --commit sha]`: a Claude plugin's folder as a catalog set's folder (docs/plans/connections.md, §6), read
//! as a person's import reads it (crates/duowave-apps/src/sets/import.rs), so the catalog's sets and a person's are
//! made alike. `--cards` is a JSON list of connection cards as the catalog's feed has them (`{id, version, title,
//! description, connection}`): a plugin's server becomes the card it matches, the built-in ones counted too.

use std::path::PathBuf;

use anyhow::Context;
use serde_json::{json, Value};

use super::{option, Usage};
use crate::mcp::mcp_cards::{self, Card, Cards, Source};

pub fn main(args: &[String]) -> anyhow::Result<()> {
    let usage = || {
        Usage(
            "duowave set-from-plugin <plugin folder> <out folder> --id p-<12 hex> [--cards cards.json] \
             [--repo owner/name --path folder --commit sha]"
                .into(),
        )
    };
    let folders: Vec<&String> = args.iter().take_while(|arg| !arg.starts_with("--")).collect();
    let (Some(plugin), Some(out)) = (folders.first(), folders.get(1)) else { return Err(usage().into()) };
    let id = option(args, "id").filter(|id| crate::plugins::manifest::random_id(id)).ok_or_else(usage)?;
    let mut catalog = Vec::new();
    if let Some(file) = option(args, "cards") {
        let text = std::fs::read_to_string(file).with_context(|| file.to_string())?;
        let list: Vec<Value> = serde_json::from_str(&text).with_context(|| format!("{file}: a JSON list of cards"))?;
        for entry in &list {
            catalog.push(
                Card::read(entry, Source::Main { signed: true }).map_err(|why| anyhow::anyhow!("{file}: {why}"))?,
            );
        }
    }
    let cards = Cards::of(mcp_cards::built_in(), catalog);
    let mut source = json!({ "from": "github" });
    for field in ["repo", "path", "commit"] {
        if let Some(value) = option(args, field) {
            source[field] = json!(value);
        }
    }
    let not_taken = crate::sets::import::set_folder(&PathBuf::from(plugin), &PathBuf::from(out), id, &cards, source)
        .map_err(|why| anyhow::anyhow!(why))?;
    println!("{out}: set {id}");
    for line in not_taken {
        println!("  not taken: {line}");
    }
    Ok(())
}
