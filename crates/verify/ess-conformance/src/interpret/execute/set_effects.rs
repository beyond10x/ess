//! Filtered set effects select from the pre-outcome store, then apply writes in declaration order.
use super::{
    act, at_rest, input, Acted, EssIr, Node, ResolvedCommand, ResolvedEffect, ResolvedInstance,
    ResolvedOutcome, ResolvedPayloadField, Row, State, Undetermined, Value, Work,
};
use ess_compiler::ir::{ResolvedEntity, ResolvedField};
use ess_primitives::facts::{FactPath, FactSource, FactValue, Scales};
use ess_primitives::predicate::{Predicate, Truth};
use std::collections::{BTreeMap, BTreeSet};

struct Plan<'a> {
    entity: &'a ResolvedEntity,
    effect: ResolvedEffect,
    sets: &'a [ResolvedPayloadField],
    keys: Vec<Node>,
    /// One row per element of an input list (ess/23, beyond10x/ess#459): the rows are named by
    /// the elements rather than selected, and `keys` is empty.
    each: Option<&'a ess_compiler::ir::ResolvedEach>,
    /// The subject's identity where an `each:` entry is over the subject's own entity: an element
    /// naming it is skipped, the subject itself excepted as under every `affects:` entry.
    excepted: Option<Node>,
}

#[derive(Clone, Copy)]
struct Eligibility<'a> {
    excluded: Option<&'a Node>,
    effect: Option<&'a ResolvedEffect>,
    /// The subject row a `subject.` operand reads, and its entity.
    subject: Option<(&'a ResolvedEntity, &'a Row)>,
}

/// The rows an `instances:` outcome changed (ess/16), with each as it was before the outcome.
pub(super) struct Changed {
    /// How many rows the outcome changed or removed: `{count: changed}`.
    pub(super) count: usize,
    /// Each changed row as it was immediately before the outcome, its identity among its fields,
    /// in ascending order of identity (ess/25, beyond10x/ess#531): the rows an event published
    /// once per changed row is for.
    pub(super) rows: Vec<(Node, Row)>,
}

/// None means this is not an instances outcome. A count of 0 is its successful zero-match result.
pub(super) fn apply(
    ir: &EssIr,
    spec: &ResolvedCommand,
    outcome: &ResolvedOutcome,
    before: &State,
    supplied: &super::Context<'_>,
    work: &mut Work<'_>,
) -> Result<Option<Changed>, Undetermined> {
    if outcome.instances.is_none() && outcome.affects.is_empty() {
        return Ok(None);
    }
    let input = input::flatten(ir, spec, supplied)
        .map_err(|error| Undetermined::Request(error.to_string()))?;
    let mut plans = Vec::new();
    if let Some(set) = &outcome.instances {
        let entity = ir.entity(&set.entity);
        plans.push(Plan {
            entity,
            effect: set.effect.clone(),
            sets: &outcome.sets,
            keys: select(
                ir,
                before,
                entity,
                &set.filter,
                (&input, supplied.caller),
                None,
                Eligibility {
                    excluded: None,
                    effect: Some(&set.effect),
                    subject: None,
                },
            )?,
            each: None,
            excepted: None,
        });
    }
    if !outcome.affects.is_empty() {
        let (entity, key, row) = subject(ir, outcome, before, supplied)?;
        let fields = fields(entity);
        let facts = row_facts(ir, &fields, entity, key, row)?;
        for affect in &outcome.affects {
            let affected = ir.entity(&affect.entity);
            let effect = affect_effect(affect);
            // An `each:` entry (ess/23, beyond10x/ess#459) names its rows by the elements of its
            // list, which [`carry_out`] reads in the order written.
            let Some(filter) = &affect.filter else {
                plans.push(Plan {
                    entity: affected,
                    // From ess/27 the entry may move or remove the row an element names
                    // (beyond10x/ess#596).
                    effect,
                    sets: &affect.sets,
                    keys: Vec::new(),
                    each: affect.each.as_ref(),
                    excepted: (affected.name == entity.name).then(|| key.clone()),
                });
                continue;
            };
            let keys = select(
                ir,
                before,
                affected,
                filter,
                (&input, supplied.caller),
                Some(&facts),
                Eligibility {
                    excluded: (affected.name == entity.name).then_some(key),
                    effect: affect.moves.is_some().then_some(&effect),
                    subject: Some((entity, row)),
                },
            )?;
            plans.push(Plan {
                entity: affected,
                effect,
                sets: &affect.sets,
                keys,
                each: None,
                excepted: None,
            });
        }
    }
    let (count, mut rows) = carry_out(ir, plans, supplied, &input, work)?;
    // `instances:` stands alone among the plans, so every row changed is one of its own.
    rows.sort_by(|(left, _), (right, _)| left.cmp(right));
    Ok(outcome.instances.as_ref().map(|_| Changed { count, rows }))
}

/// What one `affects:` entry does to each row it selects: from ess/22 it may move them
/// (beyond10x/ess#229), a selected row resting outside the move's `from` states being skipped as
/// under `instances:`; from ess/23 it may remove them (beyond10x/ess#452); otherwise it updates.
fn affect_effect(affect: &ess_compiler::ir::ResolvedAffect) -> ResolvedEffect {
    if affect.deletes {
        return ResolvedEffect::Deletes;
    }
    affect
        .moves
        .clone()
        .map_or(ResolvedEffect::Updates, |transition| {
            ResolvedEffect::Moves { transition }
        })
}

/// Every plan applied to `work`, in declaration order, over the rows each selected from the store
/// before the outcome; each row left in place is then checked at rest. Returns how many rows the
/// plans changed or removed, and each selected row they changed or removed as it was before, with
/// its identity among its fields.
fn carry_out(
    ir: &EssIr,
    plans: Vec<Plan<'_>>,
    supplied: &super::Context<'_>,
    input: &input::InputFacts<'_>,
    work: &mut Work<'_>,
) -> Result<(usize, Vec<(Node, Row)>), Undetermined> {
    let mut applied = 0;
    let mut changed = Vec::new();
    let mut touched = BTreeSet::new();
    for (occurrence, plan) in plans.into_iter().enumerate() {
        if let Some(each) = plan.each {
            for key in elements(ir, &plan, each, occurrence, (supplied, input), work)? {
                touched.insert((plan.entity.name.clone(), key));
                applied += 1;
            }
            continue;
        }
        for key in plan.keys {
            // A validated model removes no row another plan also selects: a deleting entry stands
            // alone over its entity and excludes the subject (ess/23, beyond10x/ess#452). One that
            // did is a request this model does not decide, not a panic.
            let row = work
                .next
                .instance_typed(&plan.entity.name, &key)
                .ok_or_else(|| {
                    Undetermined::Request(
                        "a set effect selects a row another set effect of the branch removed"
                            .into(),
                    )
                })?
                .clone();
            work.location = vec![
                "set-effect".into(),
                occurrence.to_string(),
                "row".into(),
                plan.entity.name.to_string(),
                format!("{key:?}"),
                "sets".into(),
            ];
            let mut was = row.clone();
            was.fields
                .insert(plan.entity.identity.name.clone(), Value::Known(key.clone()));
            let after = match act(ir, plan.sets, &plan.effect, &row, supplied, work)? {
                Acted::Rests(after) => after,
                Acted::Removed => {
                    if let Some(held) = work.next.instances.get_mut(&plan.entity.name) {
                        held.remove(&key);
                    }
                    applied += 1;
                    changed.push((key, was));
                    continue;
                }
                Acted::NotFromHere => {
                    return Err(Undetermined::Request(
                        "a selected set row cannot undergo its declared effect".into(),
                    ))
                }
            };
            validate_writes(ir, plan.sets, &after)?;
            work.next
                .instances
                .entry(plan.entity.name.clone())
                .or_default()
                .insert(key.clone(), after);
            touched.insert((plan.entity.name.clone(), key.clone()));
            applied += 1;
            changed.push((key, was));
        }
    }
    for (entity, key) in touched {
        at_rest(ir, &work.next, &entity, &key)?;
    }
    Ok((applied, changed))
}

/// One `each:` entry applied to `work` (ess/23, beyond10x/ess#459): for each element of its input
/// list, in order, the row the element's identity member names is updated if held and created in
/// the lifecycle's `initial` state if not, and comes to hold the entry's `sets:` and the element's
/// members it reads; an element naming the subject is skipped, the subject itself excepted.
///
/// From ess/27 (beyond10x/ess#596) only the elements the entry's filter selects are read, and an
/// entry that moves or removes its rows acts on held rows only: an element naming no row, or a row
/// resting outside the move's `from` states, is skipped; a removed row is taken out of `work`.
/// Returns the identities of the rows left resting that the entry wrote, in the order written; an
/// empty list writes nothing.
fn elements(
    ir: &EssIr,
    plan: &Plan<'_>,
    each: &ess_compiler::ir::ResolvedEach,
    occurrence: usize,
    (supplied, input): (&super::Context<'_>, &input::InputFacts<'_>),
    work: &mut Work<'_>,
) -> Result<Vec<Node>, Undetermined> {
    let entity = plan.entity;
    let Some(Node::Seq(items)) = supplied.get(&each.list) else {
        return Err(Undetermined::Request(format!(
            "`input.{}` holds no list for an `each:` entry",
            each.list
        )));
    };
    let mut written = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        let Node::Map(members) = item else {
            return Err(Undetermined::Request(format!(
                "element {index} of `input.{}` is not a struct",
                each.list
            )));
        };
        let key = members
            .get(&each.member)
            .filter(|value| **value != Node::Null)
            .cloned()
            .ok_or_else(|| Undetermined::NoValue {
                what: format!(
                    "the identity `{}.{}` of element {index} of `input.{}`",
                    each.binder, each.member, each.list
                ),
            })?;
        // The subject itself is excepted, as under every `affects:` entry: it holds what its own
        // branch writes.
        if plan.excepted.as_ref() == Some(&key) {
            continue;
        }
        if !ElementFacts::selects(each, input, index) {
            continue;
        }
        work.location = vec![
            "set-effect".into(),
            occurrence.to_string(),
            "element".into(),
            index.to_string(),
            "sets".into(),
        ];
        // Updated if held, created in `initial` if not; moved or removed only if held. A held row
        // is taken out of `work` while `act` reads it, which reads no row of `work.next`, and
        // rests again under its identity below unless removed; an error discards `work` whole.
        let held = work
            .next
            .instances
            .get_mut(&entity.name)
            .and_then(|rows| rows.remove(&key));
        let names_held = !matches!(plan.effect, ResolvedEffect::Updates);
        let mut after = if let Some(held) = held {
            match act(ir, plan.sets, &plan.effect, &held, supplied, work)? {
                Acted::Rests(after) => after,
                Acted::NotFromHere => {
                    work.next
                        .instances
                        .entry(entity.name.clone())
                        .or_default()
                        .insert(key, held);
                    continue;
                }
                Acted::Removed => continue,
            }
        } else if names_held {
            continue;
        } else {
            let mut fields = BTreeMap::new();
            super::write(ir, plan.sets, supplied, &mut fields, work)?;
            Row {
                state: entity.lifecycle.initial.clone(),
                fields,
            }
        };
        for read in &each.reads {
            match members
                .get(&read.member)
                .filter(|value| **value != Node::Null)
            {
                Some(value) => {
                    let value = Value::Known(value.clone());
                    super::history::validate(ir, &read.target_type, &value)?;
                    after.fields.insert(read.target.clone(), value);
                }
                None if read.target_type.is_optional() => {
                    after.fields.remove(&read.target);
                }
                None => {
                    return Err(Undetermined::NoValue {
                        what: format!(
                            "`{}.{}` of element {index}, which `{}` requires",
                            each.binder, read.member, read.target
                        ),
                    })
                }
            }
        }
        validate_writes(ir, plan.sets, &after)?;
        work.next
            .instances
            .entry(entity.name.clone())
            .or_default()
            .insert(key.clone(), after);
        written.push(key);
    }
    Ok(written)
}

/// One element of an `each:` entry's list as its filter reads it (ess/27, beyond10x/ess#596):
/// `<binder>.<member>` is the member of element `index`, `input.<field>` the command's input.
struct ElementFacts<'a> {
    input: &'a input::InputFacts<'a>,
    list: &'a str,
    binder: &'a str,
    index: usize,
}

impl ElementFacts<'_> {
    /// Whether `each`'s filter selects element `index`: always where it has none. Only a filter
    /// that holds selects the element. The input is supplied whole, so one left unknown reads a
    /// member the element leaves out, which selects nothing.
    fn selects(
        each: &ess_compiler::ir::ResolvedEach,
        input: &input::InputFacts<'_>,
        index: usize,
    ) -> bool {
        each.filter.as_ref().is_none_or(|filter| {
            filter.evaluate(&ElementFacts {
                input,
                list: &each.list,
                binder: &each.binder,
                index,
            }) == Truth::True
        })
    }

    fn rebind(&self, path: &FactPath) -> Option<FactPath> {
        let (first, rest) = path.segments().split_first()?;
        if first == self.binder {
            return Some(FactPath::from_segments(
                self.list
                    .split('.')
                    .map(str::to_owned)
                    .chain([self.index.to_string()])
                    .chain(rest.iter().cloned()),
            ));
        }
        (first == "input" && !rest.is_empty()).then(|| FactPath::from_segments(rest))
    }
}

impl FactSource for ElementFacts<'_> {
    fn fact(&self, path: &FactPath) -> Option<FactValue> {
        self.input.fact(&self.rebind(path)?)
    }
    fn present(&self, path: &FactPath) -> bool {
        self.rebind(path)
            .is_some_and(|path| self.input.present(&path))
    }
    fn observed_presence(&self, path: &FactPath) -> Option<bool> {
        self.rebind(path)
            .map_or(Some(false), |path| self.input.observed_presence(&path))
    }
    fn observe(&self, path: &FactPath) -> Option<FactValue> {
        self.input.observe(&self.rebind(path)?)
    }
    fn cardinality(&self, path: &FactPath) -> Option<usize> {
        self.input.cardinality(&self.rebind(path)?)
    }
    fn scales(&self) -> &Scales {
        self.input.scales()
    }
    fn orders_as_instant(&self, path: &FactPath) -> bool {
        self.rebind(path)
            .is_some_and(|path| self.input.orders_as_instant(&path))
    }
    fn orders_text_by_bytes(&self, path: &FactPath) -> bool {
        self.rebind(path)
            .is_some_and(|path| self.input.orders_text_by_bytes(&path))
    }
}

fn validate_writes(
    ir: &EssIr,
    sets: &[ResolvedPayloadField],
    after: &Row,
) -> Result<(), Undetermined> {
    for field in sets {
        match after.fields.get(&field.target) {
            Some(value) => super::history::validate(ir, &field.target_type, value)?,
            None if field.target_type.is_optional() => {}
            None => {
                return Err(Undetermined::NoValue {
                    what: format!("set field `{}`", field.target),
                })
            }
        }
    }
    Ok(())
}

fn subject<'a>(
    ir: &'a EssIr,
    outcome: &ResolvedOutcome,
    store: &'a State,
    supplied: &'a BTreeMap<String, Node>,
) -> Result<(&'a ResolvedEntity, &'a Node, &'a Row), Undetermined> {
    let declared = outcome.subject.as_ref().ok_or_else(|| {
        Undetermined::Request("secondary effects require an existing subject".into())
    })?;
    let ResolvedInstance::Supplied { field } = &declared.instance else {
        return Err(Undetermined::Request(
            "secondary effects require a supplied subject".into(),
        ));
    };
    let entity = ir.entity(&declared.entity);
    let key = ess_compiler::ir::read_input(supplied, &field.name).ok_or_else(|| {
        Undetermined::Request("secondary effect subject identity is absent".into())
    })?;
    let row = store
        .instance_typed(&entity.name, key)
        .ok_or_else(|| Undetermined::Request("secondary effect subject is not held".into()))?;
    Ok((entity, key, row))
}

pub(super) fn fields(entity: &ResolvedEntity) -> Vec<ResolvedField> {
    let mut fields = entity.fields.clone();
    fields.push(entity.identity.clone());
    fields
}

pub(super) fn row_facts<'a>(
    ir: &'a EssIr,
    fields: &'a [ResolvedField],
    entity: &ResolvedEntity,
    key: &Node,
    row: &Row,
) -> Result<super::history::Facts<'a>, Undetermined> {
    let mut row = row.clone();
    row.fields
        .insert(entity.identity.name.clone(), Value::Known(key.clone()));
    super::history::Facts::row(ir, fields, &row)
}

fn select(
    ir: &EssIr,
    store: &State,
    entity: &ResolvedEntity,
    filter: &Predicate,
    // The input, and the caller the command is sent as, which a filter reads from ess/39
    // (beyond10x/ess#636).
    (input, caller): (&input::InputFacts<'_>, Option<&super::caller::Caller<'_>>),
    subject: Option<&super::history::Facts<'_>>,
    eligibility: Eligibility<'_>,
) -> Result<Vec<Node>, Undetermined> {
    let fields = fields(entity);
    let mut selected = Vec::new();
    for (key, row) in store
        .instances_of(&entity.name)
        .filter(|(key, _)| Some(*key) != eligibility.excluded)
    {
        if matches!(eligibility.effect, Some(ResolvedEffect::Moves { transition })
            if !transition.from.contains(&row.state))
        {
            continue;
        }
        let held = row;
        let row = row_facts(ir, &fields, entity, key, row)?;
        match row.evaluate_with(|candidate| {
            let read = Facts {
                row: candidate,
                input,
                subject: subject.map(|facts| facts as &dyn FactSource),
                published: None,
                related: None,
            };
            filter.evaluate(&super::caller::Facts::new(&read, caller, &fields, None))
        }) {
            Truth::True => selected.push(key.clone()),
            Truth::False => {}
            // Only a filter that holds selects a row. A filter left unknown because a field it
            // reads is absent (an `Optional<…>` row or subject field holding nothing, or an
            // Optional input left out) does not hold, so the row is not selected; one left
            // unknown by a value the store never observed stays undecidable.
            Truth::Unknown if only_absent(filter, entity, held, eligibility.subject) => {}
            Truth::Unknown => {
                return Err(Undetermined::Undecidable {
                    outcome: format!("set effect on {}", entity.name),
                    guard: format!("{filter:?}"),
                })
            }
        }
    }
    Ok(selected)
}

/// Whether every row or subject field `filter` reads that holds no value is an `Optional<…>` one
/// holding nothing: what makes an unknown filter a row left unselected rather than an undecidable
/// effect. A required field never written, or a value the store holds as unobserved (a generated
/// value no history recorded), keeps it undecidable. An `input.` operand is supplied or absent,
/// never unknown.
fn only_absent(
    filter: &Predicate,
    entity: &ResolvedEntity,
    row: &Row,
    subject: Option<(&ResolvedEntity, &Row)>,
) -> bool {
    filter.fact_paths().into_iter().all(|path| {
        let segments = path.segments();
        let (owner, held, field) = match segments.split_first() {
            Some((first, rest)) if first == "input" && !rest.is_empty() => return true,
            Some((first, rest)) if first == "subject" && !rest.is_empty() => match subject {
                Some((owner, held)) => (owner, held, &rest[0]),
                None => return true,
            },
            Some((first, _)) => (entity, row, first),
            None => return true,
        };
        match held.fields.get(field) {
            Some(Value::Absent) => true,
            Some(value) => !value.unobserved(),
            None => {
                owner.identity.name == *field
                    || owner
                        .fields
                        .iter()
                        .any(|declared| declared.name == *field && declared.type_ref.is_optional())
            }
        }
    })
}

pub(super) struct Facts<'a> {
    pub(super) row: &'a dyn FactSource,
    pub(super) input: &'a dyn FactSource,
    pub(super) subject: Option<&'a dyn FactSource>,
    /// The values of its own outcome's payload a value read's selector reads (ess/27,
    /// beyond10x/ess#549); `None` for every other predicate.
    pub(super) published: Option<Published<'a>>,
    /// The stored rows of each entity a selector's rows quantifier walks, by the entity's name as
    /// the quantifier writes it (ess/27, beyond10x/ess#551); `None` for every other predicate, whose
    /// rows quantifier, refused by validation, stays `Unknown`.
    pub(super) related: Option<&'a Related<'a>>,
}

/// The rows of each entity a selector's rows quantifier walks, read from the store before the
/// branch is selected, by the entity's name as the quantifier writes it (ess/27,
/// beyond10x/ess#551).
pub(super) type Related<'a> = BTreeMap<String, Vec<super::history::Facts<'a>>>;

/// One related row, lent to a quantifier that walks it.
struct Lent<'a>(&'a dyn FactSource);

impl FactSource for Lent<'_> {
    fn fact(&self, path: &FactPath) -> Option<FactValue> {
        self.0.fact(path)
    }
    fn observe(&self, path: &FactPath) -> Option<FactValue> {
        self.0.observe(path)
    }
    fn present(&self, path: &FactPath) -> bool {
        self.0.present(path)
    }
    fn observed_presence(&self, path: &FactPath) -> Option<bool> {
        self.0.observed_presence(path)
    }
    fn scales(&self) -> &Scales {
        self.0.scales()
    }
    fn orders_as_instant(&self, path: &FactPath) -> bool {
        self.0.orders_as_instant(path)
    }
    fn now(&self) -> Option<ess_primitives::time::Rfc3339Instant> {
        self.0.now()
    }
    fn orders_text_by_bytes(&self, path: &FactPath) -> bool {
        self.0.orders_text_by_bytes(path)
    }
    fn cardinality(&self, path: &FactPath) -> Option<usize> {
        self.0.cardinality(path)
    }
    fn rows(&self, entity: &str) -> Option<Vec<Box<dyn FactSource + '_>>> {
        self.0.rows(entity)
    }
}

/// The published values one selector reads: `facts` holds the value of `reads[i]` under the root
/// [`Published::slot`]`(i)`, so a path is routed to it only where it names a listed read, never by
/// the candidate entity's fields.
#[derive(Clone, Copy)]
pub(super) struct Published<'a> {
    pub(super) facts: &'a dyn FactSource,
    pub(super) reads: &'a [ess_compiler::ir::ResolvedPublishedRead],
}

impl Published<'_> {
    /// The root `reads[index]`'s value is held under in [`Published::facts`].
    pub(super) fn slot(index: usize) -> String {
        format!("read{index}")
    }

    /// `payload.<event>.<field>[.<member>…]` routed to the value of the listed read it names, as
    /// the path below that value's root; `None` for any other path.
    fn route(&self, path: &FactPath) -> Option<FactPath> {
        let (root, rest) = path.segments().split_first()?;
        if root != ess_domain::command::published_operand::ROOT {
            return None;
        }
        self.reads.iter().enumerate().find_map(|(index, read)| {
            let event = read.event.name().segments();
            let after = rest.strip_prefix(event)?;
            let (field, members) = after.split_first()?;
            (*field == read.field).then(|| {
                FactPath::from_segments(std::iter::once(Self::slot(index)).chain(members.to_vec()))
            })
        })
    }
}

impl Facts<'_> {
    fn source(&self, path: &FactPath) -> Option<(&dyn FactSource, FactPath)> {
        if let Some(published) = &self.published {
            if let Some(routed) = published.route(path) {
                return Some((published.facts, routed));
            }
        }
        let (first, rest) = path.segments().split_first()?;
        match (first.as_str(), rest.is_empty()) {
            ("input", false) => Some((self.input, FactPath::from_segments(rest))),
            ("subject", false) => Some((self.subject?, FactPath::from_segments(rest))),
            _ => Some((self.row, path.clone())),
        }
    }
}
impl FactSource for Facts<'_> {
    fn fact(&self, path: &FactPath) -> Option<FactValue> {
        self.source(path)
            .and_then(|(source, path)| source.fact(&path))
    }
    fn present(&self, path: &FactPath) -> bool {
        self.source(path)
            .is_some_and(|(source, path)| source.present(&path))
    }
    fn observed_presence(&self, path: &FactPath) -> Option<bool> {
        self.source(path).map_or(Some(false), |(source, path)| {
            source.observed_presence(&path)
        })
    }
    fn observe(&self, path: &FactPath) -> Option<FactValue> {
        self.source(path)
            .and_then(|(source, path)| source.observe(&path))
    }
    fn cardinality(&self, path: &FactPath) -> Option<usize> {
        self.source(path)
            .and_then(|(source, path)| source.cardinality(&path))
    }
    fn scales(&self) -> &Scales {
        self.input.scales()
    }
    fn orders_as_instant(&self, path: &FactPath) -> bool {
        self.source(path)
            .is_some_and(|(source, path)| source.orders_as_instant(&path))
    }
    fn orders_text_by_bytes(&self, path: &FactPath) -> bool {
        self.source(path)
            .is_some_and(|(source, path)| source.orders_text_by_bytes(&path))
    }
    fn rows(&self, entity: &str) -> Option<Vec<Box<dyn FactSource + '_>>> {
        let rows = self.related?.get(entity)?;
        Some(
            rows.iter()
                .map(|row| Box::new(Lent(row)) as Box<dyn FactSource + '_>)
                .collect(),
        )
    }
}
