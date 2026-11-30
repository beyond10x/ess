//! In-memory ports for the Rust query synthesized from `caller-view-rows.yaml`, a view whose
//! `filter:` reads `caller.account_id`, and the line protocol
//! `tests/generated_view_queries.rs` drives them through.
//!
//! No behaviour and no query is written here: `Write` and `MyNotes` reach
//! `example_types::behaviour::Generated`. This file supplies only what the specification leaves to
//! the implementor: where the notes are stored, in which order the store lists them, the caller's
//! account and the identities assigned.
//!
//! One request per line, tab-separated: `write`, the caller's account and the note's text, answered
//! `written`; or `read` and the caller's account, answered `rows: ` and the texts read, comma
//! separated. A refusal is answered `none: <why>`. The account `-` is a caller whose credential
//! states none.

use std::io::{BufRead, Write as _};

use example_types::behaviour::{Context, Generated, NoteStorage};
use example_types::primitives::Uuid;
use example_types::v::obligations::{MyNotesQuery, WriteBehavior};
use example_types::v::{NoteId, NoteSnapshot, Write, WriteOutcome};

/// The notes in the order they were first stored, and the caller of the request being answered.
#[derive(Default)]
struct Ports {
    notes: Vec<NoteSnapshot>,
    account: String,
    minted: u32,
}

impl NoteStorage for Ports {
    fn get(&self, identity: &NoteId) -> Option<NoteSnapshot> {
        self.notes
            .iter()
            .find(|held| held.data.note_id == *identity)
            .cloned()
    }

    fn put(&mut self, snapshot: NoteSnapshot) {
        match self
            .notes
            .iter_mut()
            .find(|held| held.data.note_id == snapshot.data.note_id)
        {
            Some(held) => *held = snapshot,
            None => self.notes.push(snapshot),
        }
    }

    fn delete(&mut self, identity: &NoteId) {
        self.notes.retain(|held| held.data.note_id != *identity);
    }

    fn list(&self) -> Vec<NoteSnapshot> {
        self.notes.clone()
    }
}

impl Context for Ports {
    /// The account the request is sent as; `-` is a caller whose credential states none.
    fn caller_account_id(&self) -> Option<String> {
        (self.account != "-").then(|| self.account.clone())
    }

    fn generate_example_v_note_id(&mut self) -> NoteId {
        self.minted += 1;
        NoteId(Uuid(format!("00000000-0000-4000-8000-{:012}", self.minted)))
    }
}

fn main() {
    let mut system = Generated::new(Ports::default());
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.expect("the test writes lines");
        let fields: Vec<&str> = line.split('\t').collect();
        fields[1].clone_into(&mut system.ports.account);
        let answer = match fields[0] {
            "write" => system
                .write(Write {
                    text: fields[2].to_owned(),
                })
                .map(|outcome| match outcome {
                    WriteOutcome::Written { .. } => "written".to_owned(),
                }),
            "read" => system.my_notes().map(|rows| {
                let texts: Vec<String> = rows.into_iter().map(|row| row.text).collect();
                format!("rows: {}", texts.join(","))
            }),
            other => panic!("`{other}` is not a request of the probe"),
        };
        let answer = answer.unwrap_or_else(|refused| format!("none: {refused}"));
        writeln!(stdout, "{answer}").expect("the test reads lines");
        stdout.flush().expect("the test reads lines");
    }
}
