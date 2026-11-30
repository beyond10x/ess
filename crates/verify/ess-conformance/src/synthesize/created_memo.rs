//! The row a creating branch makes ([`super::created_owned`]), made once per model and context and
//! answered from memory after that.
//!
//! Every scenario that acts on a row starts by creating one, and most ask exactly what the one
//! before them asked: the same creator, the same input, the same owner. Each invariant scenario of
//! an entity runs another of its branches on a row arranged afresh, and the stored-row searches
//! create the same first row under every goal; with a creator guarded by a related row, each of
//! those creations searched for that related row again. The row depends on nothing but the
//! arguments, the model and the thread's arrangement context (the keys [`super::made`] uses), so it
//! is kept per model, keyed on all of those, for as long as the model is being synthesized.
//!
//! Answering from memory does not change what a search decides: the beside searches the creation
//! cut ([`super::related_guard::cuts`]) count as cut again.
//!
//! The setup run of a creating branch arranged as its own scenario
//! ([`super::related_guard`]'s `as_own_scenario`) is kept the same way ([`own_arranged`]): every
//! scenario of every command that needs such a row asks for it again with the same command,
//! outcome, chosen values and bound rows, and before it was kept a model of a few hundred
//! scenarios took about 30 times as long to synthesize as the release before the arrangement took
//! chosen values.
//!
//! A chosen value that no branch of the command reads ([`unread`]) decides nothing in that
//! arrangement: the arrangement only carries it into the input it sends. So it is kept out of the
//! key, and a later ask differing only there is answered by the arrangement already built with
//! its own value sent. A creator searched for a row that another command reads tries many inputs
//! differing in such fields, and with each one in the key, a creation that reads a second related
//! row (a grant and the class it names) was arranged afresh for every one of them: a reduced
//! model of such a creation took 585 s to synthesize, and 378 s with such fields out of the key.
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::rc::Rc;

use super::memo_key::{Actors, Key};
use super::related_guard::OwnArranged;
use super::{
    ActorRef, Arrangement, Distinction, Driver, EntityHandle, EssIr, Node, QualifiedName,
    RefusalCause, ResolvedCommand, Unreachable,
};

/// The rows created for one model, and its setup runs arranged as their own scenario.
struct Kept {
    ir: *const EssIr,
    rows: BTreeMap<Key, Entry>,
    own: BTreeMap<Key, OwnEntry>,
    /// Where they are parked when the model is no longer remembered ([`Parked`]).
    parked: Option<Rc<Parked>>,
}

/// The rows created for a model and its setup runs, parked with the memory [`super::made`] keeps
/// for the model ([`super::made::kept`]) between two syntheses of it.
///
/// A model whose actors carry attributes is read once per caller assignment, and a reading is
/// synthesized whole and again for each command focused on (`super::caller`). [`super::made`]
/// keeps what a model made across those syntheses where the reading keeps the model; the rows
/// created here were dropped with each synthesis and created again by the next one, under the same
/// keys. Parked beside that memory, they last exactly as long as it does.
type Parked = RefCell<Option<(BTreeMap<Key, Entry>, BTreeMap<Key, OwnEntry>)>>;

/// One creation's result, and how many searches for a row beside it cut.
#[derive(Clone)]
struct Entry {
    made: Result<Arrangement, Unreachable>,
    cuts: usize,
}

/// One setup run arranged as its own scenario, how many searches for a row beside it cut, and the
/// chosen values it was built with that no branch of its command reads ([`unread`]).
#[derive(Clone)]
struct OwnEntry {
    made: Result<OwnArranged, RefusalCause>,
    cuts: usize,
    unread: BTreeMap<String, Node>,
}

thread_local! {
    /// The rows created per model, innermost model last ([`remember`]).
    static KEPT: RefCell<Vec<Kept>> = const { RefCell::new(Vec::new()) };
    /// How many creations were asked on this thread, and how many of them were made.
    static ASKED: Cell<u64> = const { Cell::new(0) };
    static MADE: Cell<u64> = const { Cell::new(0) };
    /// Set while every creation is made afresh ([`unkept`]).
    static UNKEPT: Cell<bool> = const { Cell::new(false) };
}

/// Keeps the rows created for one model until dropped. See [`remember`].
pub(super) struct Remembered {
    pushed: bool,
}

impl Drop for Remembered {
    fn drop(&mut self) {
        if self.pushed {
            let top = KEPT.with(|kept| kept.borrow_mut().pop());
            if let Some(Kept {
                rows,
                own,
                parked: Some(parked),
                ..
            }) = top
            {
                *parked.borrow_mut() = Some((rows, own));
            }
        }
    }
}

/// Remembers the rows created for `ir` until the returned guard drops. A model already remembered
/// innermost keeps its memory, and one [`super::made`] remembers innermost gets back the rows
/// parked with that memory ([`Parked`]).
pub(super) fn remember(ir: &EssIr) -> Remembered {
    let at = std::ptr::from_ref(ir);
    if KEPT.with(|kept| {
        kept.borrow()
            .last()
            .is_some_and(|top| std::ptr::eq(top.ir, at))
    }) {
        return Remembered { pushed: false };
    }
    let parked = super::made::kept(ir, "created rows", || Parked::new(None));
    let (rows, own) = parked
        .as_ref()
        .and_then(|parked| parked.borrow_mut().take())
        .unwrap_or_default();
    KEPT.with(|kept| {
        kept.borrow_mut().push(Kept {
            ir: at,
            rows,
            own,
            parked,
        });
    });
    Remembered { pushed: true }
}

/// What `run` returns, how many creations it asked and how many of them were made rather than
/// answered from memory.
pub(super) fn counting<R>(run: impl FnOnce() -> R) -> (R, u64, u64) {
    let asked = ASKED.with(Cell::get);
    let made = MADE.with(Cell::get);
    let out = run();
    (
        out,
        ASKED.with(Cell::get) - asked,
        MADE.with(Cell::get) - made,
    )
}

/// The count of [`ASKED`] on this thread.
pub(super) fn taken_asked() -> u64 {
    ASKED.with(std::cell::Cell::get)
}

/// The count of [`MADE`] on this thread.
pub(super) fn taken_made() -> u64 {
    MADE.with(std::cell::Cell::get)
}

/// Adds `more` to the count of [`MADE`] on this thread.
pub(super) fn add_made(more: u64) {
    MADE.with(|it| it.set(it.get() + more));
}

/// Adds `more` to the count of [`ASKED`] on this thread.
pub(super) fn add_asked(more: u64) {
    ASKED.with(|it| it.set(it.get() + more));
}

/// What `run` returns with every creation made afresh, as before the memory existed.
pub(super) fn unkept<R>(run: impl FnOnce() -> R) -> R {
    let previous = UNKEPT.with(|it| it.replace(true));
    let out = run();
    UNKEPT.with(|it| it.set(previous));
    out
}

/// Whether every one is made afresh on this thread ([`unkept`]).
pub(super) fn is_unkept() -> bool {
    UNKEPT.with(Cell::get)
}

/// The key a creation is kept under: every argument and every thread-local the creation reads.
/// `None` for a creator the model does not declare as such (one projected for a related guard),
/// which has no stable name to be kept by.
///
/// Of the rows held for the runs advancing them, only those of an entity the creating command can
/// reach ([`reach`]) are in the key, as in [`own_key`]: a creation arranges and reads rows of no
/// other entity.
#[allow(clippy::too_many_arguments)]
fn key(
    ir: &EssIr,
    entity: &EntityHandle,
    creator: &Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    arranging: &[&EntityHandle],
    owner: Option<&(String, Arrangement)>,
    input: Option<&BTreeMap<String, Node>>,
) -> Option<Key> {
    let declared = ir
        .commands()
        .get(&creator.command.name)
        .is_some_and(|command| std::ptr::eq(command, creator.command));
    let outcome = creator
        .command
        .outcomes
        .iter()
        .position(|outcome| std::ptr::eq(outcome, creator.outcome))
        .filter(|_| declared)?;
    let within = reach(ir, creator.command);
    Some(super::memo_key::of(format_args!(
        "{entity:?}|{}|{outcome}|{:?}|{actors}|{distinction:?}|{}|{owner:?}|{input:?}|{}|{:?}|{}|{}|{}",
        creator.command.name,
        creator.effect,
        Arranging(arranging, &within),
        super::subject_fact::held_key_within(ir, &within),
        super::earlier_runs::captured(),
        crate::witness::under_test_read_key_within(&senders(ir, creator.command)),
        super::related_guard::open_key_within(&senders(ir, creator.command)),
        super::dropped_key(),
        actors = Actors(actors),
    )))
}

/// `make`'s row, from memory where this model asked the same creation in the same context before.
/// A model not remembered innermost is answered by `make` every time.
#[allow(clippy::too_many_arguments)]
pub(super) fn created_owned(
    ir: &EssIr,
    entity: &EntityHandle,
    creator: &Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    arranging: &[&EntityHandle],
    owner: Option<&(String, Arrangement)>,
    input: Option<&BTreeMap<String, Node>>,
    make: impl FnOnce() -> Result<Arrangement, Unreachable>,
) -> Result<Arrangement, Unreachable> {
    ASKED.with(|count| count.set(count.get() + 1));
    let held = !UNKEPT.with(Cell::get)
        && KEPT.with(|kept| {
            kept.borrow()
                .last()
                .is_some_and(|top| std::ptr::eq(top.ir, ir))
        });
    let key = held
        .then(|| {
            key(
                ir,
                entity,
                creator,
                actors,
                distinction,
                arranging,
                owner,
                input,
            )
        })
        .flatten();
    let Some(key) = key else {
        MADE.with(|count| count.set(count.get() + 1));
        return make();
    };
    let known = KEPT.with(|kept| {
        kept.borrow()
            .last()
            .and_then(|top| top.rows.get(&key).cloned())
    });
    if let Some(known) = known {
        super::related_guard::add_cuts(known.cuts);
        return known.made;
    }
    // No borrow is held while making: the creations below ask the memory too.
    let before = super::related_guard::cuts();
    MADE.with(|count| count.set(count.get() + 1));
    let created = make();
    let cuts = super::related_guard::cuts().saturating_sub(before);
    KEPT.with(|kept| {
        if let Some(top) = kept.borrow_mut().last_mut() {
            if std::ptr::eq(top.ir, ir) {
                top.rows.insert(
                    key,
                    Entry {
                        made: created.clone(),
                        cuts,
                    },
                );
            }
        }
    });
    created
}

/// The key a setup run arranged as its own scenario is kept under: every argument and every
/// thread-local the arrangement reads, the open arrangements and the whole caller-reading context
/// ([`super::threads::Context`]) among them. `None` for a command the model does not declare as
/// such (one projected for a related guard), which has no stable name to be kept by. Of the chosen
/// values, `chosen` holds every field and the value only of a field some branch reads
/// ([`split_chosen`]).
///
/// Of the rows held for the runs advancing them ([`super::subject_fact::holding`]), only those of
/// an entity the arrangement can reach ([`reach`]) are in the key: the arrangement reads a held row
/// only for an entity it arranges or the owner of one.
///
/// Two thread-locals a scenario sets around its runs are left out, as no arrangement reads them:
/// the names the scenario's earlier runs captured ([`super::earlier_runs`]), read only where an
/// outcome scenario arranges its view companions, and the branch under test where it copies no
/// `Optional` input, for which [`crate::witness::copied_under_test`] answers nothing for every
/// command ([`crate::witness::under_test_read_key`]). Every scenario of every command that needs
/// the row asks under a scope of its own, so with either in the key no arrangement is found
/// again; the committed suite bytes are the proof that the arrangement reads neither.
fn own_key(
    ir: &EssIr,
    driver: &Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    (bound, chosen): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        Option<&Keyed>,
    ),
) -> Option<Key> {
    let declared = ir
        .commands()
        .get(&driver.command.name)
        .is_some_and(|command| std::ptr::eq(command, driver.command));
    let outcome = driver
        .command
        .outcomes
        .iter()
        .position(|outcome| std::ptr::eq(outcome, driver.outcome))
        .filter(|_| declared)?;
    Some(super::memo_key::of(format_args!(
        "{}|{outcome}|{:?}|{actors}|{distinction:?}|{bound:?}|{chosen:?}|{}|{}|{}|{}|{:?}",
        driver.command.name,
        driver.effect,
        super::subject_fact::held_key_within(ir, &reach(ir, driver.command)),
        crate::witness::under_test_read_key(),
        super::related_guard::open_key(),
        super::dropped_key(),
        super::threads::Context::current(),
        actors = Actors(actors),
    )))
}

/// The commands an arrangement of `command` can send: `command`, and every command that creates,
/// moves or deletes a row of an entity it can reach ([`reach`]). Kept per model.
pub(super) fn senders(ir: &EssIr, command: &ResolvedCommand) -> Rc<BTreeSet<QualifiedName>> {
    let make = || {
        let within = reach(ir, command);
        let mut senders: BTreeSet<QualifiedName> = ir
            .commands()
            .values()
            .filter(|writer| {
                writer.outcomes.iter().any(|outcome| {
                    outcome
                        .subject
                        .as_ref()
                        .is_some_and(|subject| within.contains(subject.entity.name()))
                        || outcome
                            .instances
                            .as_ref()
                            .is_some_and(|instances| within.contains(instances.entity.name()))
                        || outcome
                            .affects
                            .iter()
                            .any(|affect| within.contains(affect.entity.name()))
                })
            })
            .map(|writer| writer.name.clone())
            .collect();
        senders.insert(command.name.clone());
        senders
    };
    super::made::kept(ir, &format!("own-scenario senders|{}", command.name), make)
        .unwrap_or_else(|| Rc::new(make()))
}

/// The entities being arranged around a creation, as its key reads them: each one the creating
/// command can reach ([`reach`]) by its handle, every other one as `_`, in order. A creation asks
/// of that list only whether it holds an entity it arranges, whether it is empty and how long it
/// is, so an entity it cannot reach decides nothing there but its place; the rows held for the
/// runs advancing them are read the same way ([`super::subject_fact::held_key_within`]).
pub(super) struct Arranging<'a>(
    pub(super) &'a [&'a EntityHandle],
    pub(super) &'a BTreeSet<QualifiedName>,
);

impl std::fmt::Display for Arranging<'_> {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_char('[')?;
        for (at, entity) in self.0.iter().enumerate() {
            if at > 0 {
                out.write_str(", ")?;
            }
            if self.1.contains(entity.name()) {
                write!(out, "{entity:?}")?;
            } else {
                out.write_char('_')?;
            }
        }
        out.write_char(']')
    }
}

/// Every qualified name written in `text`, a `Debug` rendering of the model, as
/// `QualifiedName(<name>)`.
fn names_in(text: &str) -> BTreeSet<&str> {
    text.split("QualifiedName(")
        .skip(1)
        .filter_map(|rest| rest.split(')').next())
        .collect()
}

/// The entities whose rows an arrangement of `command` can arrange or read, a superset: every
/// entity the command names, by its name or its identity type, and from each such entity its
/// owner, every entity its declaration names, and every entity named by a command that creates,
/// moves or deletes its rows, until nothing more is added. Kept per model.
pub(super) fn reach(ir: &EssIr, command: &ResolvedCommand) -> Rc<BTreeSet<QualifiedName>> {
    let make = || {
        let identities: Vec<(&QualifiedName, String)> = ir
            .entities()
            .iter()
            .map(|(name, entity)| (name, format!("{:?}", entity.identity.type_ref)))
            .collect();
        let named = |text: &str| -> Vec<QualifiedName> {
            let names = names_in(text);
            identities
                .iter()
                .filter(|(name, identity)| {
                    names.contains(name.to_string().as_str())
                        || names_in(identity).iter().any(|held| names.contains(held))
                })
                .map(|(name, _)| (*name).clone())
                .collect()
        };
        let mut reached: BTreeSet<QualifiedName> = BTreeSet::new();
        let mut open = named(&format!("{command:?}"));
        while let Some(entity) = open.pop() {
            if !reached.insert(entity.clone()) {
                continue;
            }
            // Its owner, and itself for a reference it carries.
            open.extend(
                ir.relations_carried_by(&entity)
                    .values()
                    .map(|carried| carried.source.clone()),
            );
            if let Some(declared) = ir.entities().get(&entity) {
                open.extend(named(&format!("{declared:?}")));
            }
            for writer in ir.commands().values() {
                let writes = writer.outcomes.iter().any(|outcome| {
                    outcome
                        .subject
                        .as_ref()
                        .is_some_and(|subject| *subject.entity.name() == entity)
                        || outcome
                            .instances
                            .as_ref()
                            .is_some_and(|instances| *instances.entity.name() == entity)
                        || outcome
                            .affects
                            .iter()
                            .any(|affect| *affect.entity.name() == entity)
                });
                if writes {
                    open.extend(named(&format!("{writer:?}")));
                }
            }
        }
        reached
    };
    super::made::kept(ir, &format!("own-scenario reach|{}", command.name), make)
        .unwrap_or_else(|| Rc::new(make()))
}

/// The input fields of `command` that no branch reads: named in no branch's condition, subject,
/// rows changed by a filter or secondary effects, only copied into what it sets, emits or reports.
/// Read off the `Debug` rendering of those parts, where an input field is named as a word
/// (`FactPath(input.scope)`); a name that also stands there as any other word counts as read.
/// Kept per model, for a command the model declares (a projected one shares its name).
fn unread(ir: &EssIr, command: &ResolvedCommand) -> Rc<BTreeSet<String>> {
    let make = || {
        let mut text = String::new();
        for outcome in &command.outcomes {
            let _ = writeln!(
                text,
                "{:?}|{:?}|{:?}|{:?}|{:?}",
                outcome.condition,
                outcome.subject,
                outcome.replays,
                outcome.instances,
                outcome.affects
            );
        }
        command
            .input
            .iter()
            .map(|field| field.name.clone())
            .filter(|field| !names_word(&text, field))
            .collect::<BTreeSet<String>>()
    };
    super::made::kept(ir, &format!("own-scenario unread|{}", command.name), make)
        .unwrap_or_else(|| Rc::new(make()))
}

/// Whether `word` stands in `text` with no letter, digit or `_` either side of it.
fn names_word(text: &str, word: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word).any(|(at, _)| {
        !text[..at].chars().next_back().is_some_and(part)
            && !text[at + word.len()..].chars().next().is_some_and(part)
    })
}

/// Chosen values as an own-scenario arrangement is kept by: every chosen field, with its value only
/// where a branch reads it ([`split_chosen`]).
type Keyed = BTreeMap<String, Option<Node>>;

/// `chosen` split for the key: every chosen field, with its value only where a branch reads it,
/// and the chosen values of the fields none reads ([`unread`]).
fn split_chosen(
    unread: &BTreeSet<String>,
    chosen: Option<&BTreeMap<String, Node>>,
) -> (Option<Keyed>, BTreeMap<String, Node>) {
    let mut left = BTreeMap::new();
    let keyed = chosen.map(|chosen| {
        chosen
            .iter()
            .map(|(field, value)| {
                if unread.contains(field) {
                    left.insert(field.clone(), value.clone());
                    (field.clone(), None)
                } else {
                    (field.clone(), Some(value.clone()))
                }
            })
            .collect()
    });
    (keyed, left)
}

/// `known`, built with the unread chosen values `built`, sent with the unread chosen values
/// `chosen` instead; `None` where its input does not carry each built value as it was chosen, or
/// names a row through such a field, so the arrangement may have decided it.
fn sent_with(
    known: &OwnArranged,
    built: &BTreeMap<String, Node>,
    chosen: &BTreeMap<String, Node>,
) -> Option<OwnArranged> {
    let mut sent = known.clone();
    for (field, value) in chosen {
        if known.bound.contains_key(field) || known.input.get(field) != built.get(field) {
            return None;
        }
        sent.input.insert(field.clone(), value.clone());
    }
    Some(sent)
}

/// `make`'s setup run of `driver` arranged as its own scenario, from memory where this model asked
/// the same arrangement in the same context before, a chosen value no branch reads sent as chosen
/// ([`unread`]). A model not remembered innermost, and a thread on which every creation is made
/// afresh ([`unkept`]), is answered by `make` every time.
pub(super) fn own_arranged(
    ir: &EssIr,
    driver: &Driver<'_>,
    actors: &BTreeMap<QualifiedName, ActorRef>,
    distinction: Distinction,
    (bound, chosen): (
        &BTreeMap<String, crate::scenario::InstanceName>,
        Option<&BTreeMap<String, Node>>,
    ),
    make: impl FnOnce() -> Result<OwnArranged, RefusalCause>,
) -> Result<OwnArranged, RefusalCause> {
    let held = !UNKEPT.with(Cell::get)
        && KEPT.with(|kept| {
            kept.borrow()
                .last()
                .is_some_and(|top| std::ptr::eq(top.ir, ir))
        });
    let declared = ir
        .commands()
        .get(&driver.command.name)
        .is_some_and(|command| std::ptr::eq(command, driver.command));
    if !held || !declared {
        return make();
    }
    let (keyed, left) = split_chosen(&unread(ir, driver.command), chosen);
    let Some(key) = own_key(ir, driver, actors, distinction, (bound, keyed.as_ref())) else {
        return make();
    };
    let known = KEPT.with(|kept| {
        kept.borrow()
            .last()
            .and_then(|top| top.own.get(&key).cloned())
    });
    if let Some(known) = known {
        let answered = match &known.made {
            Ok(arranged) => sent_with(arranged, &known.unread, &left).map(Ok),
            Err(cause) => Some(Err(cause.clone())),
        };
        if let Some(answered) = answered {
            super::related_guard::add_cuts(known.cuts);
            return answered;
        }
        return make();
    }
    // No borrow is held while making: the arrangement asks the memory too.
    let before = super::related_guard::cuts();
    let arranged = make();
    let cuts = super::related_guard::cuts().saturating_sub(before);
    KEPT.with(|kept| {
        if let Some(top) = kept.borrow_mut().last_mut() {
            if std::ptr::eq(top.ir, ir) {
                top.own.insert(
                    key,
                    OwnEntry {
                        made: arranged.clone(),
                        cuts,
                        unread: left,
                    },
                );
            }
        }
    });
    arranged
}
