//! In-memory ports for the Rust behaviour synthesized from the row-set probe of
//! `tests/row_sets_generated.rs`, and the line protocol that test drives them through.
//!
//! No behaviour is written here: every command reaches `rows_types::behaviour::Generated`. This
//! file supplies only what the specification leaves to the implementor: where the items are
//! stored, in which order the store lists them, the caller's account and the identities assigned.
//!
//! One request per line, tab-separated: the command, the account of the caller it is sent as, then
//! its input as `field=value`. The answer is the declared outcome's name, or `none: <why>` for the
//! typed refusal of a request no declared branch answers.

use std::io::{BufRead, Write};

use rows_types::behaviour::{Context, Generated, ItemStorage};
use rows_types::primitives::Uuid;
use rows_types::shelf::obligations::{
    ClaimBehavior, CrowdBehavior, FitBehavior, ShelveBehavior, UnlabelledBehavior,
};
use rows_types::shelf::{
    Claim, ClaimOutcome, Crowd, CrowdOutcome, Fit, FitOutcome, ItemId, ItemSnapshot, Shelve,
    ShelveOutcome, Unlabelled, UnlabelledOutcome,
};

/// The items in the order they were first stored, and the caller of the request being answered.
#[derive(Default)]
struct Ports {
    items: Vec<ItemSnapshot>,
    account: String,
    minted: u32,
}

impl ItemStorage for Ports {
    fn get(&self, identity: &ItemId) -> Option<ItemSnapshot> {
        self.items
            .iter()
            .find(|held| held.data.item_id == *identity)
            .cloned()
    }

    fn put(&mut self, snapshot: ItemSnapshot) {
        match self
            .items
            .iter_mut()
            .find(|held| held.data.item_id == snapshot.data.item_id)
        {
            Some(held) => *held = snapshot,
            None => self.items.push(snapshot),
        }
    }

    fn delete(&mut self, identity: &ItemId) {
        self.items.retain(|held| held.data.item_id != *identity);
    }

    fn list(&self) -> Vec<ItemSnapshot> {
        self.items.clone()
    }
}

impl Context for Ports {
    /// The account the request is sent as; `-` is a caller whose credential states none.
    fn caller_account_id(&self) -> Option<String> {
        (self.account != "-").then(|| self.account.clone())
    }

    fn generate_rows_shelf_item_id(&mut self) -> ItemId {
        self.minted += 1;
        ItemId(Uuid(format!("00000000-0000-4000-8000-{:012}", self.minted)))
    }
}

fn main() {
    let mut system = Generated::new(Ports::default());
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.expect("the test writes lines");
        let fields: Vec<&str> = line.split('\t').collect();
        let (command, account) = (fields[0], fields[1]);
        let value = |name: &str| {
            fields[2..]
                .iter()
                .find_map(|pair| pair.strip_prefix(name)?.strip_prefix('='))
                .map(str::to_owned)
        };
        let text = |name: &str| value(name).unwrap_or_else(|| panic!("`{name}` is sent"));
        let integer = |name: &str| text(name).parse::<i64>().expect("an integer");
        account.clone_into(&mut system.ports.account);
        let answer = match command {
            "rows.shelf.Shelve" => system
                .shelve(Shelve {
                    owner: text("owner"),
                    account_id: text("account_id"),
                    size: integer("size"),
                    label: value("label"),
                })
                .map(|outcome| match outcome {
                    ShelveOutcome::Shelved { .. } => "shelved",
                }),
            "rows.shelf.Claim" => system
                .claim(Claim {
                    owner: text("owner"),
                })
                .map(|outcome| match outcome {
                    ClaimOutcome::Claimed { .. } => "claimed",
                    ClaimOutcome::Free { .. } => "free",
                }),
            "rows.shelf.Crowd" => system
                .crowd(Crowd {
                    owner: text("owner"),
                })
                .map(|outcome| match outcome {
                    CrowdOutcome::Crowded { .. } => "crowded",
                    CrowdOutcome::Roomy { .. } => "roomy",
                }),
            "rows.shelf.Fit" => system
                .fit(Fit {
                    owner: text("owner"),
                    limit: integer("limit"),
                })
                .map(|outcome| match outcome {
                    FitOutcome::Fits { .. } => "fits",
                    FitOutcome::TooBig { .. } => "too-big",
                }),
            "rows.shelf.Unlabelled" => system
                .unlabelled(Unlabelled {
                    label: text("label"),
                })
                .map(|outcome| match outcome {
                    UnlabelledOutcome::Unlabelled { .. } => "unlabelled",
                    UnlabelledOutcome::Labelled { .. } => "labelled",
                }),
            other => panic!("`{other}` is not a command of the probe"),
        };
        let answer = answer.map_or_else(|refused| format!("none: {refused}"), str::to_owned);
        writeln!(stdout, "{answer}").expect("the test reads lines");
        stdout.flush().expect("the test reads lines");
    }
}
