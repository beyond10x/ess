//! Where a scenario's concrete values come from, and where none can be produced.
//!
//! Design §11. A scenario needs an actual command input, and the rule it is built under is one
//! sentence:
//!
//! > Never generate an arbitrary value and claim it satisfies an outcome predicate unless the
//! > generator can prove or evaluate that it does.
//!
//! [`crate::input`] makes the second half available, so this module does not have to prove anything:
//! it produces candidates, and [`InputFacts::decide`](crate::InputFacts::decide) says whether one
//! reaches the branch. What is left is choosing candidates that are *worth* deciding, in a bounded,
//! deterministic order, without a constraint solver — which §11 names as a later extension and not a
//! requirement of the first closed loop.
//!
//! # The strategy, in six rules
//!
//! 1. **One base witness per command**, built from the declared input types alone. Every field is
//!    filled, optionals included, so a guard reading one is decided rather than
//!    [`Unknown`](crate::Reason::ValueAbsent). **The one exception is presence** (ess#93): for each
//!    `Optional` member a guard tests with `defined(x)` — `exists(x)`, `x: {exists: …}` and
//!    `not defined(x)` are the same test — one further candidate leaves that member out, so both
//!    sides of the test have a witness. Where `x` is not itself optional, the member left out is
//!    the deepest optional one `x` is read through. **Omitted means absent on the wire**: the key
//!    is missing from its mapping, never present as `null`; the flattener binds nothing for either,
//!    and absence is the one a runner can send without choosing an encoding for `null`. Omissions
//!    vary slowest, after every candidate that fills them, and each is reserved inside rule 4's
//!    bound so a guard with many varied leaves cannot crowd it out. **An optional member the
//!    command cannot read is sent absent** (beyond10x/ess#546): one no guard, invariant or
//!    non-copying effect reads, and whose stored copy no branch copies onward as a value
//!    (`value_reads`) — a plain copy is not a read, except by the branch whose own scenario is
//!    being built (`under_test`) — is left out of every candidate first, and filled
//!    only in the candidate paired behind it, as a presence-policy member is
//!    (`unread_optionals`, `docs/design/unread-optional-inputs.md`). A filled optional
//!    `Timestamp`, number, `Duration` or `Bytes` leaf takes a value `apart` from every required
//!    leaf's and every other optional leaf's, so an optional deadline is never sent at the queue
//!    instant's literal unless a guard relating the two asks for it.
//! 2. **A text witness is its own fact path.** `contact` carries `"contact"` and
//!    `alternate_contact` carries `"alternate_contact"`, so two same-typed fields are never
//!    interchangeable — which is the only way a swapped binding mapping is a detectable fault rather
//!    than an invisible one (`examples/oracle-fixture/README.md`). **Under a declared `alphabet:`**
//!    (ess/11) each character of that text the alphabet does not hold becomes
//!    `alphabet[c mod |alphabet|]`, so the witness is a value the type admits. **Under a declared
//!    `prefix:`** (ess/15) the text is the prefix followed by the path, `/channel` for `channel`
//!    under `/`, before any alphabet maps it; a count resize keeps the prefix in front, and a
//!    candidate that does not start with it is refused with every other value the type refuses.
//!    **An input's
//!    `example:`** is its base at the plain instance, for every leaf kind. A text or instant whose
//!    example is a literal a guard compares it with is tried at its own witness as well, so a `!=`
//!    against the example's value has a value that refutes it.
//! 3. **Alternatives come from the guard, not from imagination.** The values a candidate varies are
//!    the fact paths the guard actually reads, and the values it tries are the literals the guard
//!    itself writes, one either side. `amount.amount > 0` is met by `1` and refuted by `0`, and
//!    neither number was invented. **Text orders by its UTF-8 bytes** (ess#94), the same in the
//!    Rust, Go and TypeScript evaluators, so `caller < "m"` is a boundary like any number's: an
//!    ordered text is tried at the literal, at the literal with one byte appended, and at the
//!    empty text. **A list a guard reads is tried with one element** (ess#94): the base keeps it
//!    `[]`, one candidate carries a single element built at `<list>.0` like any other value, and a
//!    quantifier's body is rebound onto that element — `exists t in tags: t == vip` reads
//!    `tags.0 == vip` — so its literal is what the element is tried at. `[vip]` satisfies that
//!    guard; `[]` and `[tags.0]`, the element's own path as every text witness is, refute it; each
//!    such candidate is tried first with the list widened to three elements, the one element
//!    between two built at positions of their own, then as three copies of it
//!    (`quantified_first`), so a target reading only the first element, only the last, or
//!    `forall` for `exists` is failed by the suite; and
//!    `tags.count > 0` is decided by `[]` and `[tags.0]`, because the flattener publishes an input
//!    list's `count` the way an observed collection publishes one. A list a guard reads **by
//!    position** — `tags.0 == vip` — holds that many elements already in the base, because a read
//!    that misses is `Unknown` and ends the search; the element is then varied like any leaf.
//!    **A `.count` compared with `v`** (ess#104) is tried at lengths `⌊v⌋`, `⌊v⌋ + 1` and
//!    `⌊v⌋ − 1`, up to [`MAX_COUNT_WITNESS`]: a `String` resized from its base and its other
//!    alternatives, and a list of that many copies of its element 0.
//!    **A string operator** (ess#95) is tried at its literal `L`, which satisfies it; at each
//!    guard's positive literals composed around the path's own text `b` — `P + C + b + S`,
//!    `P + b + C + S` and `P + C + S`, never with a literal the guard negates — which satisfies
//!    every positive operator of that guard at once; at the same layouts of a newtype's own
//!    invariant literals, so a refuting value the type admits is among them; and at `L′`, `L` with
//!    one character replaced, which refutes it. `caller: {starts_with: "+44"}` over a
//!    `PhoneNumber` whose invariant is `value: {starts_with: "+"}` is met by `+44` and refuted by
//!    `+4x` and `+caller`; the base `caller` is refused by the type.
//! 4. **Bounded.** At most [`MAX_CANDIDATES`] distinct inputs per outcome; a repeat — an element
//!    varied while its list is empty — is skipped, not counted. Exhausting them is a refusal that
//!    says how many were tried, never a longer search.
//! 5. **A second instance is a second witness.** Rule 2 keeps two *fields* apart; [`Distinction`]
//!    keeps two *instances* apart, by moving every leaf the walk records as far as its declared
//!    type allows. Without it, a scenario that runs one creating command twice submits one input
//!    twice.
//! 6. **The base satisfies the invariants over the input** (beyond10x/ess#234): those of every
//!    struct the input holds, read under the path the struct is built at, and those of every
//!    entity a branch copies the input into, read through the copy (`sets: {fingerprint:
//!    input.fingerprint}` beside `fingerprint.version == "v1"` reads the input's
//!    `fingerprint.version`). Where rule 2's base refuses one, the leaves it reads are tried at its
//!    literals and, for a comparison of two leaves, at each other's base, and the first value the
//!    invariants admit is the base every candidate starts from. A base that already satisfies them
//!    moves nowhere. An equality a guard writes between two leaves (`owner == ticket.owner`) tries
//!    each side at the other's base as well. Every candidate is then held to the entity
//!    invariants of the branches it can reach: one that breaks one is solved again with the leaves
//!    it moved kept where they are, or dropped, and never sent.
//!
//! # What has no witness
//!
//! A type that refers to itself, and a field whose name cannot be spelled as a fact path. Both are
//! [`WitnessGap`], and both are reported rather than worked around. Everything else in the model has
//! a value: a list is `[]` (one element where a guard reads into it, rule 3, or where a branch copies
//! it whole into a payload or a stored field, ess#196), a union is its first
//! variant in the encoding `ess-gen` publishes, and an enum is its first declared variant.
//!
//! **A map holds one entry** (beyond10x/ess#196), so a target that drops or empties a copied map
//! fails its assertion. The key is the key primitive's own witness at the map's path — `"tags"`,
//! `1`, `true` — in the spelling a setup key is read by, and it moves with the instance as every
//! leaf does (rule 5). The value is built at `<map>.0`, as a list's element is, and recorded there.
//! A quantifier over a map binds its values, and the flattener publishes them at their ordinals in
//! key order (beyond10x/ess#240), so a quantifier's body is rebound onto `<map>.0` as rule 3 rebinds
//! a list's, and the value is tried at the guard's own literal. A guard over `<map>.count`, which the flattener publishes, is tried at the empty map and at the
//! lengths rule 3 names, each further entry a copy of the first under the next instance's key. A map
//! whose key is a `Decimal`, which has no setup spelling, or whose value has no finite witness, is
//! `{}`. A value that reaches a type already being built — a type that refers to itself through a
//! map or a copied list — is unfolded once, and every map and copied list inside that one entry is
//! empty.
//!
//! **A witness is only as good as the type it is built from.** `currency: String` with no invariant
//! gets the text `"amount.currency"`, because that is every value the specification permits. An
//! implementation that refuses it is enforcing a rule the specification does not state, and the
//! suite catching that is the suite working.
//!
//! **A whole number is written `1.0` in the artifact.** [`Node::Number`] holds an
//! [`ess_primitives::facts::Number`], which is an `f64`, so an `Integer` witness serialises with a
//! fractional part it does not have. That is the value type's shape rather than a choice here — the
//! flattener refuses a genuinely fractional value for an `Integer`
//! ([`crate::input`]) — but a runner handing this straight to a JSON-typed target has to normalise
//! it, and that is worth knowing before the runner is written.
//!
//! # This walk mirrors the flattener's
//!
//! [`crate::input`] walks a declared type beside a candidate *value* to bind facts; this walks the
//! same type to *build* one. Same table, opposite directions, no shared step to factor out — with
//! one difference that matters: nothing inside a union is recorded as a leaf, because a fact path
//! cannot reach inside one, so no guard can be varied there.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ess_compiler::ir::{EntityHandle, EssIr, ResolvedBody, ResolvedCommand, ResolvedTypeRef};
use ess_domain::types::{Primitive, MAX_TYPE_DEPTH};
use ess_primitives::facts::{FactPath, FactValue, Number};
use ess_primitives::node::Node;
use ess_primitives::predicate::{
    CompareOp, DistinctKeyKind, Operand, Predicate, TextOp, TextOperand, Truth,
};
use ess_primitives::time::{CurrentTime, Rfc3339Instant};

use crate::decision::Decision;

mod relative;

/// How many candidate inputs one outcome is tried against before synthesis refuses.
///
/// A bound rather than a budget to spend: §11 asks for a constrained strategy, and the honest
/// failure of one is "the values I know how to try did not satisfy this guard", reported with the
/// number. A larger number would turn a specification that needs a solver into a slower build that
/// still cannot say so.
///
/// It bounds the walk over every ladder. Where the walk is cut short, at most this many more
/// candidates follow it, solved for the guards rather than walked (`Directed`).
pub const MAX_CANDIDATES: usize = 64;

/// Which of several instances of one entity a witness is being built for.
///
/// A view that declares an order is asserted against **two** rows or against nothing:
/// [`ViewExpectation::Ranked`](crate::ViewExpectation::Ranked) compares adjacent pairs, and a view
/// holding one row has no pair. So a scenario that asserts an order arranges further instances by
/// running the declared creating outcome again — and two runs of one command with one witness
/// submit one input twice, down to the field the entity's identity is supplied in.
///
/// A distinction moves every leaf the walk records: `0` is the plain witness every scenario's own
/// subject is built from, and each further instance takes the next number. What moves is bounded by
/// the declared type rather than by this module's imagination — a `String` grows a suffix, a
/// `Timestamp` moves a day, a number counts up — and a `Boolean` says out loud what a two-valued
/// type can do: [`Distinction`] `1` and `3` give it the same value, so two rows tie on that key
/// rather than pretend not to.
///
/// It is not a seed. The value at a distinction is a function of the path and the number, so two
/// runs over one model produce one suite (§37).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Distinction(usize);

impl Distinction {
    /// The witness a scenario's own subject is built from.
    pub const PLAIN: Self = Self(0);

    /// The witness for the `nth` further instance, counting from one.
    pub const fn further(nth: usize) -> Self {
        Self(nth)
    }

    /// The witness for an identity no scenario creates: the unknown-instance scenario's
    /// (`docs/design/typed-literals-and-unknown-instances.md`, section 2).
    ///
    /// Far past every further instance an arrangement numbers — those count from one and stop at
    /// [`MAX_CANDIDATES`] — so where a type has that many values, no arrangement reaches it.
    pub const UNKNOWN: Self = Self(1 << 20);

    /// How far from the plain witness this one is.
    pub const fn get(self) -> usize {
        self.0
    }
}

/// The wire key a union variant's value is carried under beside the tag `tag`.
///
/// `{"kind": "person", "value": …}`, or `content` where the tag is itself `value` — the encoding
/// `ess-gen` publishes in `generated/schema/types/billing.invoice.Payee.schema.json`, read from
/// there rather than decided again here, because a witness in a second encoding is a witness no
/// target can accept.
fn union_content_key(tag: &str) -> &'static str {
    ess_gen::schema::union_content_key(tag)
}

/// A construct of the input that no safe value could be produced for.
///
/// Two of them exist, and neither is a defect in this module: a type that refers to itself has no
/// finite value, and a field name that is not a fact path is a `CommandSpec` no document can
/// produce. Both travel as a refusal (§11) rather than as a value that would have been a guess.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WitnessGap {
    /// Where in the input it sits, as the path a guard would read it by.
    pub path: String,
    /// The type that has no witness, rendered.
    pub type_ref: String,
    /// Why it has none.
    pub reason: &'static str,
}

impl fmt::Display for WitnessGap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is `{}`, which {}",
            self.path, self.type_ref, self.reason
        )
    }
}

/// What a fact path lands on in a command's input, when a candidate can vary it.
///
/// Only the four shapes a [`FactValue`] can hold, because those are the only ones a guard can
/// compare — the flattener binds nothing else, so varying anything else changes no decision.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Leaf {
    /// A `Decimal` or an `Integer`; `integral` when a fractional value would be refused.
    Number {
        /// `true` for `Integer`, where `1.5` is not a value of the type.
        integral: bool,
    },
    /// Anything a fact reads as text.
    Text,
    /// A `Timestamp`, ordered by the RFC 3339 instant it names.
    Timestamp,
    /// A `Boolean`.
    Bool,
    /// Any JSON value (ess/15). No guard reads one, so it has no alternatives.
    Json,
    /// An enum, whose alternatives are its own declared variants.
    Enum {
        /// The variants, in declaration order.
        variants: Vec<String>,
    },
}

/// Every candidate input for one command, in the order synthesis tries them.
///
/// The base witness comes first when its declared types and invariants admit it. Candidates whose
/// complete values fail that check are omitted without changing the order of the remaining ones.
/// An empty result means none of this bounded strategy's candidates was admitted, not that no
/// value could ever satisfy the type's invariants.
///
/// `distinction` says which instance the input is for. [`Distinction::PLAIN`] is the witness every
/// scenario's own subject is built from; a further one moves the base value of every leaf, and the
/// ladder is built from that moved base rather than from the plain one — offering a candidate the
/// base already carries would spend a try on a value already decided.
///
/// # Errors
///
/// [`WitnessGap`] when some field of the input has no safe value at all.
pub fn candidates(
    ir: &EssIr,
    command: &ResolvedCommand,
    guards: &[&Predicate],
    distinction: Distinction,
) -> Result<Vec<BTreeMap<String, Node>>, WitnessGap> {
    search(ir, command, guards, distinction, false).map(|(inputs, _, _)| inputs)
}

/// How many goals the guard-directed search behind [`candidates`] for `guards` gave up at its
/// bound of [`MAX_DIRECTED_STEPS`] steps rather than finding no input for; with `between`, behind
/// [`candidates_between`]. `0` where it gave up none, or where the search could not run.
pub(crate) fn cut_short(
    ir: &EssIr,
    command: &ResolvedCommand,
    guards: &[&Predicate],
    distinction: Distinction,
    between: bool,
) -> usize {
    search(ir, command, guards, distinction, between).map_or(0, |(_, _, cut)| cut)
}

/// [`candidates`] with each `Decimal` leaf also tried between every two adjacent literals the
/// guards compare it with, or `None` where no such leaf has two distinct literals to go between.
///
/// Rule 3 tries each literal and one either side, so an interval between two literals less than two
/// apart holds no value it tries: `amount > 11` and `amount < 12` over a `Decimal` are satisfied
/// together by nothing on that ladder (beyond10x/ess#217). The midpoint of each such pair, at the
/// exact decimal precision the value is written in, is a value inside every interval the literals
/// bound, so over guards comparing one `Decimal` leaf with literals the search is exhaustive. It is
/// a second search a caller runs only where the first found nothing, so a witness the ladder finds
/// is the one it always was.
///
/// # Errors
///
/// [`WitnessGap`] when some field of the input has no safe value at all.
pub fn candidates_between(
    ir: &EssIr,
    command: &ResolvedCommand,
    guards: &[&Predicate],
    distinction: Distinction,
) -> Result<Option<Vec<BTreeMap<String, Node>>>, WitnessGap> {
    search(ir, command, guards, distinction, true)
        .map(|(inputs, between, _)| between.then_some(inputs))
}

/// Whether `guards` hold together of no input because one requires a list that is not `distinct`
/// (a duplicate, which takes two elements) and another requires its `.count` below two: `count < 2`,
/// `count <= 1`, `count == 0`, `count == 1`, each read as a conjunct. Anything less plain answers
/// `false`, which a caller reads as "not shown".
pub(crate) fn duplicate_capped_below_two(guards: &[&Predicate]) -> bool {
    fn conjuncts<'p>(predicate: &'p Predicate, found: &mut Vec<&'p Predicate>) {
        match predicate {
            Predicate::All(children) => children.iter().for_each(|child| conjuncts(child, found)),
            other => found.push(other),
        }
    }
    /// Whether `conjunct` bounds the count at `count` below two.
    fn caps(conjunct: &Predicate, count: &FactPath) -> bool {
        let Predicate::Compare {
            left, op, right, ..
        } = conjunct
        else {
            return false;
        };
        let (Operand::Fact(read), Operand::Literal(value)) = (left, right) else {
            return false;
        };
        let Some(value) = value.as_number().map(Number::get).filter(|_| read == count) else {
            return false;
        };
        match *op {
            CompareOp::Lt => value <= 2.0,
            CompareOp::Le | CompareOp::Eq => value < 2.0,
            CompareOp::Ne | CompareOp::Gt | CompareOp::Ge => false,
        }
    }
    let mut found = Vec::new();
    for guard in guards {
        conjuncts(guard, &mut found);
    }
    found.iter().any(|conjunct| {
        let Predicate::Not(inner) = conjunct else {
            return false;
        };
        let Predicate::Distinct(distinct) = &**inner else {
            return false;
        };
        let count = distinct.over.child("count");
        found.iter().any(|other| caps(other, &count))
    })
}

/// Whether the candidates for `guards` try a value in every region the guards' literals divide each
/// leaf into, in every combination: then no candidate deciding two guards together means no input
/// does, and an overlap nothing reached is shown empty rather than merely unreached.
///
/// Holds where every guard is built from `all`, `any`, `not` and comparisons of one input leaf with
/// a literal — an order over a number, an equality over a number, a text, a Boolean or an enum —
/// and the ladders, with the midpoints [`candidates_between`] adds, fit inside [`MAX_CANDIDATES`]
/// together. Anything else — two facts compared, a text ordered or matched, a count, a list, a
/// leaf whose type carries an invariant, an optional left out — answers `false`, which a caller
/// reads as "not shown".
pub fn exhausts(ir: &EssIr, command: &ResolvedCommand, guards: &[&Predicate]) -> bool {
    fn plain(predicate: &Predicate) -> bool {
        match predicate {
            Predicate::Always
            | Predicate::Never
            | Predicate::Truthy(_)
            | Predicate::AnyOf { .. }
            | Predicate::NoneOf { .. } => true,
            Predicate::All(children) | Predicate::Any(children) => children.iter().all(plain),
            Predicate::Not(inner) => plain(inner),
            Predicate::Compare { left, right, .. } => matches!(
                (left, right),
                (Operand::Fact(_), Operand::Literal(_)) | (Operand::Literal(_), Operand::Fact(_))
            ),
            _ => false,
        }
    }
    if !guards.iter().all(|guard| plain(guard)) {
        return false;
    }
    let mut builder = Builder::new(
        ir,
        Distinction::PLAIN,
        list_reads(guards),
        positional_reads(guards),
    )
    .reading(read_paths(guards));
    if builder.input(command, &BTreeMap::new()).is_err() {
        return false;
    }
    // A candidate breaking an entity invariant of a branch it reaches is solved again or dropped
    // (beyond10x/ess#234), so a region it stood for may go untried.
    if outcome_constraints(ir, command)
        .iter()
        .any(|held| !held.is_empty())
    {
        return false;
    }
    let mut regions: usize = 1;
    for path in read_paths(guards) {
        let Some((leaf, at_base)) = builder.leaves.get(&path) else {
            return false;
        };
        if builder.optionals.contains(&path) {
            return false;
        }
        // A newtype invariant drops candidates the ladder counted, so a region it removes was not
        // tried and an overlap there would read as empty.
        if builder
            .invariants
            .get(&path)
            .is_some_and(|invariants| !invariants.is_empty())
        {
            return false;
        }
        let literals = literals_at(guards, &path);
        let tried = match leaf {
            Leaf::Number { integral } => {
                if *integral
                    && literals
                        .iter()
                        .any(|literal| literal.as_number().is_some_and(|n| !n.is_integral()))
                {
                    return false;
                }
                let mut values = alternatives(leaf, at_base, &literals, true);
                if !*integral {
                    values.extend(midpoints(&literals));
                }
                values.len() + 1
            }
            Leaf::Bool => 2,
            Leaf::Enum { variants } => variants.len(),
            Leaf::Text => {
                if ordered_at(guards, &path)
                    || literals
                        .iter()
                        .any(|literal| matches!((literal.as_text(), at_base), (Some(text), Node::Text(base)) if text == base))
                {
                    return false;
                }
                literals.len() + 1
            }
            Leaf::Timestamp | Leaf::Json => return false,
        };
        regions = regions.saturating_mul(tried.max(1));
    }
    regions <= MAX_CANDIDATES
}

/// Whether `goal` is shown to hold for no input by the text literals it tests one leaf against:
/// `true` only where that is certain, `false` wherever it is not shown.
///
/// The goal is read as a conjunction — `all` children, `not any` children negated, `not not`
/// dropped — and every other conjunct (an `any`, a `not all`) is left out, which only widens what
/// the rest admits. Per fact path, over its text literals:
///
/// 1. a negated `starts_with x` beside a positive `starts_with y` where `y` starts with `x`, and
///    the same for `ends_with`: every text that begins (ends) with `y` begins (ends) with `x`;
/// 2. a negated `contains x` beside a positive `starts_with`, `ends_with` or `contains y` where `y`
///    contains `x`;
/// 3. an equality with a text literal `v` beside a string operator on the same path that `v`
///    decides the other way. Only where `v` names no instant, since a declared `Timestamp`
///    compares by the instant and not by the spelling.
///
/// A goal [`exhausts`] cannot show empty, because a string operator is not on its ladder, is
/// still empty when this holds: a connective's child that cannot decide it alone is no gap.
pub fn unsatisfiable(goal: &Predicate) -> bool {
    /// One string operator on a path, with its literal, and whether it is negated.
    struct Matched<'p> {
        path: &'p FactPath,
        op: TextOp,
        literal: &'p str,
        positive: bool,
    }
    fn conjuncts<'p>(
        predicate: &'p Predicate,
        positive: bool,
        matched: &mut Vec<Matched<'p>>,
        equal: &mut Vec<(&'p FactPath, &'p str)>,
    ) {
        match predicate {
            Predicate::All(children) if positive => {
                for child in children {
                    conjuncts(child, true, matched, equal);
                }
            }
            Predicate::Any(children) if !positive => {
                for child in children {
                    conjuncts(child, false, matched, equal);
                }
            }
            Predicate::Not(inner) => conjuncts(inner, !positive, matched, equal),
            Predicate::TextMatch {
                path,
                op,
                value: TextOperand::Literal(FactValue::Text(literal)),
            } => matched.push(Matched {
                path,
                op: *op,
                literal,
                positive,
            }),
            Predicate::Compare {
                left,
                op: CompareOp::Eq,
                right,
                kind: ess_primitives::predicate::CompareKind::Value,
            } if positive => {
                if let (Operand::Fact(path), Operand::Literal(FactValue::Text(literal)))
                | (Operand::Literal(FactValue::Text(literal)), Operand::Fact(path)) =
                    (left, right)
                {
                    if Rfc3339Instant::parse_rfc3339(literal).is_none()
                        && CurrentTime::parse(literal).is_none()
                    {
                        equal.push((path, literal));
                    }
                }
            }
            _ => {}
        }
    }
    let (mut matched, mut equal) = (Vec::new(), Vec::new());
    conjuncts(goal, true, &mut matched, &mut equal);
    let implied = matched.iter().filter(|held| held.positive).any(|held| {
        matched
            .iter()
            .filter(|refuted| !refuted.positive && refuted.path == held.path)
            .any(|refuted| match refuted.op {
                TextOp::StartsWith | TextOp::EndsWith if refuted.op == held.op => {
                    refuted.op.holds(held.literal, refuted.literal)
                }
                TextOp::Contains => held.literal.contains(refuted.literal),
                TextOp::StartsWith | TextOp::EndsWith => false,
            })
    });
    implied
        || equal.iter().any(|(path, value)| {
            matched
                .iter()
                .filter(|tested| tested.path == *path)
                .any(|tested| tested.op.holds(value, tested.literal) != tested.positive)
        })
}

/// The exact midpoint of every two adjacent distinct numeric literals, lowest first.
fn midpoints(literals: &[FactValue]) -> Vec<Node> {
    let mut numbers: Vec<Number> = literals.iter().filter_map(FactValue::as_number).collect();
    numbers.sort_by(|a, b| a.get().total_cmp(&b.get()));
    numbers.dedup();
    numbers
        .windows(2)
        .filter_map(|pair| midpoint(pair[0], pair[1]))
        .map(Node::Number)
        .collect()
}

/// `(a + b) / 2`, exactly where both are exact decimals and the result survives its own write;
/// otherwise the binary64 midpoint. `None` only where that is not finite.
fn midpoint(a: Number, b: Number) -> Option<Number> {
    fn parts(number: Number) -> Option<(i128, u32)> {
        let text = number.exact_text();
        let (negative, body) = match text.strip_prefix('-') {
            Some(body) => (true, body),
            None => (false, text.as_str()),
        };
        let (integer, fraction) = body.split_once('.').unwrap_or((body, ""));
        let units: i128 = format!("{integer}{fraction}").parse().ok()?;
        Some((
            if negative { -units } else { units },
            u32::try_from(fraction.len()).ok()?,
        ))
    }
    let exact = parts(a).zip(parts(b)).and_then(|((a, sa), (b, sb))| {
        let scale = sa.max(sb);
        let widen = |units: i128, from: u32| units.checked_mul(10_i128.checked_pow(scale - from)?);
        // (a + b) / 2 at one more place: (a + b) * 5 at scale + 1.
        let units = widen(a, sa)?.checked_add(widen(b, sb)?)?.checked_mul(5)?;
        let scale = scale + 1;
        let digits = units.unsigned_abs().to_string();
        let width = usize::try_from(scale).ok()?;
        let padded = format!("{digits:0>width$}", width = width + 1);
        let (integer, fraction) = padded.split_at(padded.len() - width);
        let fraction = fraction.trim_end_matches('0');
        let sign = if units < 0 { "-" } else { "" };
        let text = if fraction.is_empty() {
            format!("{sign}{integer}")
        } else {
            format!("{sign}{integer}.{fraction}")
        };
        Number::decimal_literal(&text)
    });
    exact.or_else(|| Number::new(a.get() / 2.0 + b.get() / 2.0).ok())
}

/// The candidates of a no-default command whose guards validation proved a finite partition of,
/// or `None` where that does not apply.
///
/// A newly admitted no-default partition uses exactly the domain that validation proved. Commands
/// with real defaults keep the existing candidate order.
fn finite_partition(
    ir: &EssIr,
    command: &ResolvedCommand,
    guards: &[&Predicate],
    builder: &mut Builder<'_>,
    presence_omits: &BTreeMap<FactPath, Choice>,
) -> Result<Option<Vec<BTreeMap<String, Node>>>, WitnessGap> {
    let partition =
        command.outcomes.iter().all(|outcome| {
            outcome.test_strategy != ess_domain::command::TestStrategy::DefaultBranch
        }) && guards.iter().all(|guard| {
            command
                .outcomes
                .iter()
                .filter_map(crate::when)
                .any(|ordinary| ordinary == *guard)
        });
    if !partition {
        return Ok(None);
    }
    let all_guards: Vec<_> = command.outcomes.iter().filter_map(crate::when).collect();
    let Some(cases) = ess_domain::command::finite::analyze(
        &ess_compiler::expression::Environment::new(ir, &command.input),
        &all_guards,
    ) else {
        return Ok(None);
    };
    let mut inputs = Vec::new();
    for case in cases {
        let overrides: BTreeMap<FactPath, Choice> = case
            .values
            .into_iter()
            .map(|(path, value)| {
                (
                    path,
                    Choice::Value(match value {
                        FactValue::Text(value) => Node::Text(value),
                        FactValue::Bool(value) => Node::Bool(value),
                        FactValue::Number(value) => Node::Number(value),
                    }),
                )
            })
            .collect();
        for input in paired(builder, command, &overrides, presence_omits)? {
            if !inputs.contains(&input) {
                inputs.push(input);
            }
        }
    }
    Ok(Some(admitted_inputs(ir, command, inputs)))
}

/// [`candidates`], and with `between` the midpoints [`candidates_between`] adds; the flag says
/// whether any was added.
fn search(
    ir: &EssIr,
    command: &ResolvedCommand,
    guards: &[&Predicate],
    distinction: Distinction,
    between: bool,
) -> Searched {
    crate::witness_memo::answer(ir, command, guards, distinction, between, || {
        search_uncached(ir, command, guards, distinction, between)
    })
}

/// What one [`search`] answers: the candidates, whether midpoints were added, and how many goals
/// the guard-directed search gave up at [`MAX_DIRECTED_STEPS`].
pub(crate) type Searched = Result<(Vec<BTreeMap<String, Node>>, bool, usize), WitnessGap>;

/// One fill of the literal lists of a guard: the members kept in each list, and the inputs the
/// fill is laid over.
type ListFill = (Vec<Vec<Node>>, Vec<BTreeMap<String, Node>>);

/// [`search`], run.
fn search_uncached(
    ir: &EssIr,
    command: &ResolvedCommand,
    guards: &[&Predicate],
    distinction: Distinction,
    between: bool,
) -> Searched {
    search_with(
        ir,
        command,
        guards,
        distinction,
        between,
        Goals::Every,
        Admission::Typed,
    )
}

/// Why no input the walk sends satisfies `guards`, where its declared types are the reason: the
/// first candidate the walk builds that satisfies every guard, named with the field its declared
/// type refuses and what that type says. `None` where no candidate satisfies them, or where one a
/// declared type admits does, so the types are not the reason.
///
/// A constraint of an input's declared type (alphabet, prefix, invariants) is a precondition: a
/// generated decoder refuses a value outside it before the command runs, so synthesis never sends
/// one. A refusal guard that only such a value meets is unwitnessable, and the refusal says so
/// rather than leaving the reader to find the type (an adopter report, wave D335).
///
/// # Errors
///
/// [`WitnessGap`] when some field of the input has no safe value at all.
pub(crate) fn excluded_by_type(
    ir: &EssIr,
    command: &ResolvedCommand,
    guards: &[&Predicate],
) -> Result<Option<String>, WitnessGap> {
    let (inputs, _, _) = search_with(
        ir,
        command,
        guards,
        Distinction::PLAIN,
        false,
        Goals::Satisfied,
        Admission::Raw,
    )?;
    let satisfies = |input: &BTreeMap<String, Node>| {
        crate::input::flatten(ir, command, input).is_ok_and(|facts| {
            guards
                .iter()
                .all(|guard| matches!(facts.decide(guard), Decision::Satisfied))
        })
    };
    let meeting: Vec<&BTreeMap<String, Node>> =
        inputs.iter().filter(|input| satisfies(input)).collect();
    let refused = |input: &BTreeMap<String, Node>| {
        command.input.iter().find_map(|field| {
            let value = input.get(&field.name)?;
            let error = crate::input::validate_typed_value(ir, &field.type_ref, value).err()?;
            Some((field, value.clone(), error))
        })
    };
    if meeting.iter().any(|input| refused(input).is_none()) {
        return Ok(None);
    }
    Ok(meeting
        .first()
        .and_then(|input| refused(input))
        .map(|(field, value, error)| {
            // Inside the backticks the refusal quotes its predicate in, so written without them.
            let error = error
                .strip_suffix("; setup requires True")
                .unwrap_or(&error)
                .replace('`', "");
            let value = match value.as_text() {
                Some(text) if text.len() > 32 => format!("a text of {} bytes", text.len()),
                Some(text) => format!("{text:?}"),
                None => format!("{value:?}"),
            };
            format!(
                "{} = {value} meets it, but its declared type {} refuses that value ({error}); an \
             input outside its declared type is refused before the command and never sent",
                field.name, field.type_ref
            )
        }))
}

/// Whether [`search_with`] keeps only the candidates every field's declared type admits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Admission {
    /// Only inputs a generated decoder accepts: every candidate that is sent.
    Typed,
    /// Every candidate the walk builds, to say why none was admitted ([`excluded_by_type`]).
    Raw,
}

/// The candidates for one goal: the walk [`candidates`] tries, then, where the walk was cut short,
/// inputs solved for `goal` satisfied and for nothing else
/// (<https://github.com/beyond10x/ess/issues/501>).
///
/// [`candidates`] solves every goal [`Directed`] lists, one per child of each connective, which
/// over a goal that repeats a guard inside itself is hundreds of searches; a caller asking for one
/// input that satisfies one predicate needs the first of them only. Not remembered, since no other
/// search asks for the same predicate.
///
/// # Errors
///
/// [`WitnessGap`] when some field of the input has no safe value at all.
pub(crate) fn solving(
    ir: &EssIr,
    command: &ResolvedCommand,
    goal: &Predicate,
    distinction: Distinction,
) -> Result<Vec<BTreeMap<String, Node>>, WitnessGap> {
    let (mut inputs, _, _) = search_with(
        ir,
        command,
        &[goal],
        distinction,
        false,
        Goals::Satisfied,
        Admission::Typed,
    )?;
    let satisfied = |input: &BTreeMap<String, Node>| {
        crate::input::flatten(ir, command, input)
            .is_ok_and(|facts| matches!(facts.decide(goal), Decision::Satisfied))
    };
    // Where none satisfies a goal ordering two `Integer` leaves, one of them is moved relative to
    // the other (beyond10x/ess#622); every goal a candidate already met keeps its candidates.
    if !inputs.iter().any(satisfied) {
        if let Some(bounds) = goal_bounds(ir, command, goal, distinction) {
            let moved = inputs
                .iter()
                .filter_map(|input| bounds.moved(input))
                .find(|input| {
                    satisfied(input)
                        && !admitted_inputs(ir, command, vec![input.clone()]).is_empty()
                });
            inputs.extend(moved);
        }
    }
    Ok(inputs)
}

/// Whether the bounds `goal` places on the `Integer` leaves of `command`'s input, two of which it
/// compares with each other, admit no values at all — the leaves' declared ranges included — so
/// that no input satisfies it (beyond10x/ess#622). `false` for a goal comparing no two such leaves.
pub(crate) fn infeasible(ir: &EssIr, command: &ResolvedCommand, goal: &Predicate) -> bool {
    goal_bounds(ir, command, goal, Distinction::PLAIN).is_some_and(|bounds| bounds.infeasible())
}

/// The bounds `goal` places on the `Integer` leaves of `command`'s input and on their declared
/// ranges ([`relative::Bounds`]); `None` where it compares no two of them.
fn goal_bounds(
    ir: &EssIr,
    command: &ResolvedCommand,
    goal: &Predicate,
    distinction: Distinction,
) -> Option<relative::Bounds> {
    let mut builder = Builder::new(
        ir,
        distinction,
        list_reads(&[goal]),
        positional_reads(&[goal]),
    )
    .reading(read_paths(&[goal]));
    builder.input(command, &BTreeMap::new()).ok()?;
    relative::Bounds::of(
        goal,
        &|path| {
            matches!(
                builder.leaves.get(path),
                Some((Leaf::Number { integral: true }, _))
            )
        },
        &|path| builder.invariants.get(path).cloned().unwrap_or_default(),
    )
}

/// Which goals [`Directed`] solves for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Goals {
    /// Every goal [`Directed::goals`] lists.
    Every,
    /// Each guard satisfied, and nothing else.
    Satisfied,
}

/// [`search_uncached`], solving `goals` where the walk is cut short.
#[allow(clippy::too_many_lines)]
fn search_with(
    ir: &EssIr,
    command: &ResolvedCommand,
    guards: &[&Predicate],
    distinction: Distinction,
    between: bool,
    goals: Goals,
    admission: Admission,
) -> Searched {
    let mut added = false;
    // How many goals the guard-directed search gave up at its step bound ([`MAX_DIRECTED_STEPS`]).
    let mut cut = 0;
    // A quantifier's body reads its element through a binder. Rebound onto the element a one-
    // element list carries — `t == vip` over `tags` becomes `tags.0 == vip` — it is an ordinary
    // guard over an ordinary leaf, and rule 3 finds its literal like any other.
    let mut expanded: Vec<Predicate> = guards.iter().map(|guard| (*guard).clone()).collect();
    for guard in guards {
        element_bodies(guard, &mut expanded);
    }
    let expanded: Vec<&Predicate> = expanded.iter().collect();

    let mut builder = Builder::new(
        ir,
        distinction,
        list_reads(&expanded),
        // The guards as written, not the rebound quantifier bodies: `tags.0` in a body is the
        // element a candidate may add, not a position the author read.
        positional_reads(guards),
    )
    .reading(read_paths(&expanded));
    // The base witness records every leaf the ladders below are built from; `enumerate` builds it
    // again as its first candidate.
    builder.input(command, &BTreeMap::new())?;
    // A leaf no guard reads holds a value its own type admits in every candidate, so the walk is
    // not spent on a base that type refuses (https://github.com/beyond10x/ess/issues/511).
    ground_invariants(&mut builder, command, &read_paths(&expanded))?;
    // The base satisfies the invariants over the input, of its structs and of the entities a
    // branch copies it into (beyond10x/ess#234), before any ladder is drawn from it.
    let constrained = outcome_constraints(ir, command);
    repair(&mut builder, command, &constrained)?;
    // A presence policy (beyond10x/ess#139) is observable only on an absent value, so an optional
    // input, or an optional member of one, copied into a field that declares one and read by no
    // guard is sent absent in every candidate first: each candidate is tried with those members
    // absent before it is tried filled. A member of a copied struct is spelled as its policy spells
    // absence (`null` under `null_when_absent`), so the struct is expected exactly as a correct
    // implementation publishes it; a top-level input is left out. Whichever branch a candidate
    // selects, the first one it takes publishes the policy fields absent, and an implementation
    // that spells the absence the other way fails. No guard reads such a member, so this never
    // changes the branch.
    let mut presence_omits =
        presence_inputs(ir, command, &read_paths(&expanded), &builder.optionals);
    // An optional member the command cannot read is sent absent first in the same way
    // (beyond10x/ess#546): filling it claims a value no branch, invariant or later step asked
    // for, and an implementation that acts on it answers a scenario that never mentioned it.
    for path in unread_optionals(ir, command, &builder, &expanded, &constrained) {
        presence_omits.entry(path).or_insert(Choice::Omit);
    }
    // A guard that says what an absent value compares as, `coalesce(is_error, true) == false`, is
    // decided where the value is absent, so a member read only that way is sent absent first in
    // the same way, wherever a candidate does not set it: each branch that does not need it
    // present is witnessed on its absence (beyond10x/ess#620). Only commands with such a guard
    // get it, so every other suite keeps its bytes.
    for path in coalesced_absences(&expanded, &builder.optionals) {
        presence_omits.entry(path).or_insert(Choice::Omit);
    }

    // A finite partition answers admitted inputs only; the raw walk is the ladders below.
    if !between && admission == Admission::Typed {
        if let Some(inputs) = finite_partition(ir, command, guards, &mut builder, &presence_omits)?
        {
            return Ok((
                within_invariants(&mut builder, command, &constrained, inputs)?,
                false,
                0,
            ));
        }
    }

    let mut ladders: BTreeMap<FactPath, Vec<Choice>> = BTreeMap::new();
    for path in read_paths(&expanded) {
        let Some((leaf, at_base)) = builder.leaves.get(&path) else {
            // A path the guard reads and the input does not bind as a scalar: a list's count, a
            // map, the inside of a union, or a segment no type declares. The list is varied below;
            // no value this module chooses changes the rest, and `InputFacts::decide` is what
            // names which of them it is.
            continue;
        };
        let mut alternatives = alternatives(
            leaf,
            at_base,
            &literals_at(&expanded, &path),
            ordered_at(&expanded, &path),
        );
        if between && matches!(leaf, Leaf::Number { integral: false }) {
            // Tried first: they are what this second search adds.
            let mut inside: Vec<Node> = midpoints(&literals_at(&expanded, &path))
                .into_iter()
                .filter(|value| value != at_base && !alternatives.contains(value))
                .collect();
            added |= !inside.is_empty();
            inside.append(&mut alternatives);
            alternatives = inside;
        }
        if let (Leaf::Text, Node::Text(base)) = (leaf, at_base) {
            let invariants = builder.invariants.get(&path).map_or(&[][..], Vec::as_slice);
            for text in text_alternatives(&expanded, invariants, &path, base) {
                let node = Node::Text(text);
                if &node != at_base && !alternatives.contains(&node) {
                    alternatives.push(node);
                }
            }
        }
        // A base the repair moved onto the guard's own literal is tried at its own witness too,
        // so the guard is still refuted by some candidate (beyond10x/ess#234).
        if let Some(original) = builder.unrepaired.get(&path) {
            if original != at_base && !alternatives.contains(original) {
                alternatives.push(original.clone());
            }
        }
        // A text or instant whose example is itself a literal the guard compares it with has that
        // literal left off its ladder, which excludes the base, and a text or instant ladder holds
        // nothing but the guard's literals to refute the comparison with: one more value is tried,
        // so `!=` and `==` against the example's value each keep their other side. It is the
        // leaf's own witness, or the next instance's where the example is that witness, moved
        // onto a value the leaf's type admits where the type refuses it (adversary pass 1 of
        // story:a-text-inequality-against-an-example-is-refuted). A number, a boolean and an enum
        // are tried at values beside their literals already. Only such a leaf gets it, so every
        // other suite keeps its bytes.
        if let (Leaf::Text | Leaf::Timestamp, Node::Text(example), Some(witnesses)) =
            (leaf, at_base, builder.unexampled.get(&path))
        {
            let on_literal = literals_at(&expanded, &path)
                .iter()
                .any(|literal| literal.as_text() == Some(example.as_str()));
            if on_literal {
                if let Some(other) = witnesses
                    .iter()
                    .filter(|witness| *witness != at_base)
                    .find_map(|witness| admitted_witness(&builder, &path, witness, at_base))
                {
                    if !alternatives.contains(&other) {
                        alternatives.push(other);
                    }
                }
            }
        }
        if !alternatives.is_empty() {
            ladders.insert(path, alternatives.into_iter().map(Choice::Value).collect());
        }
    }
    equality_copies(&builder, &expanded, false, &mut ladders);
    offset_copies(&builder, &expanded, &mut ladders);
    text_copies(&builder, &expanded, &mut ladders);
    part_copies(&builder, &expanded, &mut ladders);
    count_ladders(&builder, &expanded, &mut ladders);
    let mut ladders: Vec<(FactPath, Vec<Choice>)> = ladders.into_iter().collect();

    // Omissions vary slowest, so every candidate that fills the optionals is tried before any
    // that leaves one out: an omitted value makes a comparison that reads it `Unknown`, and an
    // `Unknown` ends the search for its outcome.
    let omitted = omissions(&expanded, &builder.optionals);
    ladders.extend(
        omitted
            .iter()
            .map(|path| (path.clone(), vec![Choice::Omit])),
    );
    // Rule 4 bounds the list of *distinct* candidates. An element's alternatives change nothing
    // while its list is empty, so the enumeration produces the same input more than once, and a
    // repeat is skipped rather than counted. Where the bound cuts the enumeration short, each
    // omission's own candidate — every other value at its base — is reserved inside it, so a guard
    // with many varied leaves cannot crowd the absent side of `defined(x)` out of it.
    let mut inputs = enumerate(&mut builder, command, &ladders, &omitted, &presence_omits)?;
    // A text a guard measures in UTF-8 bytes is tried first at each length it is decided at as text
    // with fewer scalars and UTF-16 units than bytes, so the branch it witnesses is sent text on
    // which no other measure agrees — even where the base text is already that long in ASCII
    // (`docs/design/expression-family-source22.md`, "String `.utf8_bytes`"). Only commands with
    // such a guard get it, so every other suite keeps its bytes.
    wide_first(&mut builder, command, &expanded, &mut inputs)?;
    // A case-insensitive guard's refuting side is witnessed by a one-character change of its
    // literal, not by whatever base text happens to refute it: a target comparing only lengths, or
    // only the first byte folded, accepts the base and passes (beyond10x/ess#140). Tried first, so
    // it is the input the refuting branch is sent; a satisfying branch skips it. Only commands
    // with such a guard get it, so every other suite keeps its bytes.
    let mut refuting = Vec::new();
    for (path, text) in refutations_at(&builder, &expanded) {
        let input = builder.input(
            command,
            &BTreeMap::from([(path, Choice::Value(Node::Text(text)))]),
        )?;
        if !refuting.contains(&input) {
            refuting.push(input);
        }
    }
    if !refuting.is_empty() {
        inputs.retain(|input| !refuting.contains(input));
        refuting.extend(inputs);
        inputs = refuting;
        inputs.truncate(MAX_CANDIDATES);
    }
    // And each such member alone left out, every other leaf at its base, is tried before any
    // other candidate: the branch that one absence selects is sent it, even where the candidates
    // before it fill every other member (beyond10x/ess#620).
    let mut absent = Vec::new();
    for path in coalesced_absences(&expanded, &builder.optionals) {
        let input = builder.input(command, &BTreeMap::from([(path, Choice::Omit)]))?;
        if !absent.contains(&input) {
            absent.push(input);
        }
    }
    if !absent.is_empty() {
        inputs.retain(|input| !absent.contains(input));
        absent.extend(inputs);
        inputs = absent;
        inputs.truncate(MAX_CANDIDATES);
    }
    // A `distinct` guard is decided by lists that hold two or more elements ([`decisive_first`]).
    let inputs = decisive_first(&mut builder, command, &expanded, inputs)?;
    // A list a quantifier walks holds one element in every candidate so far, so its deciding
    // element is also the first and the last: each such candidate is also tried with that list
    // widened, before it is tried as it is ([`quantified_first`]).
    let mut inputs = quantified_first(&builder, command, &expanded, inputs);
    // A list several existentials compare with literals of their own is tried once holding each
    // of them, every other leaf at its base: a one-element list holds one at most
    // (beyond10x/ess#761). Tried last, so a branch an earlier candidate witnessed keeps it. Only
    // commands with such a guard get it, so every other suite keeps its bytes.
    let member_lists = member_literals(guards);
    for (list, members) in &member_lists {
        let mut input = builder.input(command, &BTreeMap::new())?;
        if crate::synthesize::set_at(
            &mut input,
            &list.to_string(),
            Some(Node::Seq(members.clone())),
        ) && !inputs.contains(&input)
        {
            inputs.push(input);
        }
    }
    // Several such lists are each filled in one candidate, and every candidate so far has them all
    // filled on top of its other leaves: a guard over two lists, or over a list and another input
    // whose base value refutes it, is decided by neither alone. Appended after, so a branch an
    // earlier candidate witnessed keeps it, and bounded by [`MAX_CANDIDATES`]. Then each literal
    // alone left out of its list, every other list full and every other leaf at its base: the
    // refuting side of each child of such a guard.
    if !member_lists.is_empty() {
        let base = builder.input(command, &BTreeMap::new())?;
        let mut hosts = vec![base.clone()];
        hosts.extend(inputs.clone());
        let mut fills: Vec<ListFill> = Vec::new();
        let full: Vec<Vec<Node>> = member_lists.iter().map(|(_, m)| m.clone()).collect();
        fills.push((full.clone(), hosts));
        for (at, (_, members)) in member_lists.iter().enumerate() {
            for left_out in 0..members.len() {
                let mut lists = full.clone();
                lists[at].remove(left_out);
                fills.push((lists, vec![base.clone()]));
            }
        }
        let mut added = 0;
        for (lists, hosts) in fills {
            for mut input in hosts {
                let all_set = member_lists
                    .iter()
                    .zip(lists.iter())
                    .all(|((list, _), held)| {
                        crate::synthesize::set_at(
                            &mut input,
                            &list.to_string(),
                            Some(Node::Seq(held.clone())),
                        )
                    });
                if all_set && !inputs.contains(&input) && added < MAX_CANDIDATES {
                    inputs.push(input);
                    added += 1;
                }
            }
        }
    }
    // Where the bound cut the walk short, the leaves late in path order never left their first
    // values, and a guard over them was refused. What the walk tried stays first, in its order, so
    // a branch it witnessed is sent the input it was always sent; only a caller that found nothing
    // in it reaches the guard-directed candidates after it.
    if product(&ladders) > MAX_CANDIDATES {
        let (solved, gave_up) =
            Directed::new(&mut builder, command, guards, &ladders, goals).solve()?;
        cut = gave_up;
        extend_paired(&mut builder, command, &solved, &presence_omits, &mut inputs)?;
    }
    if admission == Admission::Raw {
        return Ok((inputs, added, cut));
    }
    let inputs = admitted_inputs(ir, command, inputs);
    Ok((
        within_invariants(&mut builder, command, &constrained, inputs)?,
        added,
        cut,
    ))
}

/// One base witness for a table of declared fields that is not a command's input — an event's
/// payload, a binding's delivery context (beyond10x/ess#195) — at `distinction`.
///
/// The base value [`candidates`] starts from, by the same rules. Two fields of one table differ
/// only where the witness is built from the field's path: `String`, `Uuid`, `Json`, and what is
/// made of them. `Integer`, `Decimal`, `Timestamp`, `Duration`, `Bytes`, `Boolean` and an enum
/// take their value from `distinction` alone, so two such fields of one type carry one value at
/// one distinction; a caller that must keep them apart gives each field its own distinction, as
/// delivery-context synthesis does. Two distinctions give a field different values where its type
/// has two. Every value is checked against its declared type and invariants.
///
/// # Errors
///
/// [`WitnessGap`] when a field has no safe value, or none its declared invariants admit.
pub(crate) fn fields(
    ir: &EssIr,
    fields: &[ess_compiler::ir::ResolvedField],
    distinction: Distinction,
) -> Result<BTreeMap<String, Node>, WitnessGap> {
    let mut builder = Builder::new(ir, distinction, BTreeSet::new(), BTreeMap::new());
    let mut values = BTreeMap::new();
    for field in fields {
        let path = FactPath::new(&field.name).map_err(|_| WitnessGap {
            path: field.name.clone(),
            type_ref: field.type_ref.to_string(),
            reason: "is named in a way no fact path can spell, so no guard could read it",
        })?;
        let Some(value) = builder.member(&field.type_ref, &path, &BTreeMap::new(), 0, true)? else {
            continue;
        };
        if crate::input::validate_typed_value(ir, &field.type_ref, &value).is_err() {
            return Err(WitnessGap {
                path: field.name.clone(),
                type_ref: field.type_ref.to_string(),
                reason: "has no base value its declared invariants admit",
            });
        }
        values.insert(field.name.clone(), value);
    }
    Ok(values)
}

/// A bounded existence candidate for history proofs. It carries no observed-value authority.
/// Uses the ordinary primitive bases, but tries productive union alternatives and empty recursive
/// containers without changing synthesis's existing candidate ordering.
#[allow(
    clippy::items_after_statements,
    clippy::too_many_lines,
    reason = "the bounded recursive builder is private to this proof candidate operation"
)]
pub(crate) fn proof_base(
    ir: &EssIr,
    kind: &ResolvedTypeRef,
    budget: &crate::input::ProofBudget,
) -> Option<Node> {
    budget.witness_candidate()?;
    fn build(
        ir: &EssIr,
        kind: &ResolvedTypeRef,
        budget: &crate::input::ProofBudget,
        active: &mut BTreeSet<String>,
        depth: usize,
    ) -> Option<Node> {
        budget.charge(1).ok()?;
        if depth > MAX_TYPE_DEPTH {
            return None;
        }
        match kind {
            ResolvedTypeRef::Optional { .. } => Some(Node::Null),
            ResolvedTypeRef::List { .. } => Some(Node::Seq(Vec::new())),
            ResolvedTypeRef::Map { .. } => Some(Node::Map(BTreeMap::new())),
            ResolvedTypeRef::Primitive { name } => {
                budget.charge(128).ok()?;
                Some(primitive_value(
                    *name,
                    &FactPath::new("generated").expect("static path"),
                    Distinction::PLAIN,
                ))
            }
            ResolvedTypeRef::Declared { name } => {
                let declared = ir.named_type(name);
                for segment in declared.name.segments() {
                    budget.charge(1 + segment.len()).ok()?;
                }
                let key = declared.name.to_string();
                if !active.insert(key.clone()) {
                    return None;
                }
                let result = (|| match &declared.body {
                    ResolvedBody::Newtype {
                        of,
                        prefix,
                        alphabet,
                        ..
                    } => {
                        let mut value = build(ir, of, budget, active, depth + 1)?;
                        if let Node::Text(text) = &mut value {
                            if let Some(prefix) = prefix {
                                budget.charge(prefix.len().checked_add(text.len())?).ok()?;
                                *text = with_prefix(text, prefix);
                            }
                            if let Some(alphabet) = alphabet {
                                budget
                                    .charge(alphabet.len().checked_mul(text.len().max(1))?)
                                    .ok()?;
                                *text = into_alphabet(text, alphabet);
                            }
                        }
                        Some(value)
                    }
                    ResolvedBody::Enum { variants } => {
                        let variant = variants.first()?;
                        budget.charge(variant.name().len()).ok()?;
                        Some(Node::Text(variant.name().to_owned()))
                    }
                    ResolvedBody::Struct { fields, .. } => {
                        let mut values = BTreeMap::new();
                        for field in fields {
                            budget.charge(1 + field.name.len()).ok()?;
                            values.insert(
                                field.name.clone(),
                                build(ir, &field.type_ref, budget, active, depth + 1)?,
                            );
                        }
                        Some(Node::Map(values))
                    }
                    ResolvedBody::Union { tag, variants } => {
                        for (label, kind) in variants {
                            budget.witness_candidate()?;
                            budget.charge(1 + tag.len() + label.len()).ok()?;
                            let built = match kind {
                                Some(kind) => build(ir, kind, budget, active, depth + 1)
                                    .map(|value| (ess_gen::schema::union_content_key(tag), value)),
                                // A unit variant (ess/22) is the tag alone.
                                None => None,
                            };
                            if kind.is_none() || built.is_some() {
                                let mut value =
                                    BTreeMap::from([(tag.clone(), Node::Text(label.clone()))]);
                                if let Some((content, built)) = built {
                                    value.insert(content.into(), built);
                                }
                                let value = Node::Map(value);
                                if crate::input::validate_typed_value_bounded(
                                    ir,
                                    &ResolvedTypeRef::Declared { name: name.clone() },
                                    &value,
                                    budget,
                                )
                                .is_ok()
                                {
                                    return Some(value);
                                }
                            }
                        }
                        None
                    }
                })();
                active.remove(&key);
                result
            }
        }
    }
    build(ir, kind, budget, &mut BTreeSet::new(), 0)
}

/// The optional inputs, and optional members of inputs, that a branch copies into an emitted event
/// field declaring a presence policy or holding a struct member that does (beyond10x/ess#139), and
/// that no guard reads — neither the input itself nor anything under it.
///
/// Only a direct `input.<field>` copy: `{input: x, else: {generated: true}}` mints a value when
/// the input is absent, so leaving it out observes nothing about the policy.
fn presence_inputs(
    ir: &EssIr,
    command: &ResolvedCommand,
    read: &BTreeSet<FactPath>,
    optionals: &BTreeSet<FactPath>,
) -> BTreeMap<FactPath, Choice> {
    let mut found = BTreeMap::new();
    for outcome in &command.outcomes {
        for payload in &outcome.payload {
            let Some(event) = ir.events().get(payload.event.name()) else {
                continue;
            };
            for field in &payload.fields {
                let ess_compiler::ir::ResolvedPayloadValue::InputField { field: source, .. } =
                    &field.value
                else {
                    continue;
                };
                let Some(target) = event
                    .fields
                    .iter()
                    .find(|declared| declared.name == field.target)
                else {
                    continue;
                };
                let Ok(root) = FactPath::new(source) else {
                    continue;
                };
                if read
                    .iter()
                    .any(|read| read.segments().first() == root.segments().first())
                {
                    continue;
                }
                // The field itself, and every member of a struct it is under no `Optional` of —
                // the leaves a suite carries a policy on — read at the same path in the input.
                let mut declaring = Vec::new();
                policy_members(ir, target, &root, 0, &mut declaring);
                // A member of a copied struct is spelled as its policy spells an absent value, because
                // the whole struct is asserted as the value sent. A top-level field is left out: no
                // value is asserted for an input that was not sent, only its declared shape.
                for (path, presence) in declaring {
                    if optionals.contains(&path) {
                        let member = path.segments().len() > 1;
                        found.entry(path).or_insert(
                            if member && presence == ess_domain::types::Presence::NullWhenAbsent {
                                Choice::Null
                            } else {
                                Choice::Omit
                            },
                        );
                    }
                }
            }
        }
    }
    found
}

/// The paths under `at` of `field` and of every struct member it reaches through newtypes and
/// structs that declare a presence policy. Stops at an `Optional` below the field itself, where a
/// suite carries no policy (`synthesize::mark_presence`), and at [`MAX_TYPE_DEPTH`].
fn policy_members(
    ir: &EssIr,
    field: &ess_compiler::ir::ResolvedField,
    at: &FactPath,
    depth: usize,
    found: &mut Vec<(FactPath, ess_domain::types::Presence)>,
) {
    if depth > MAX_TYPE_DEPTH {
        return;
    }
    if let Some(presence) = field
        .naming
        .presence
        .and_then(ess_domain::types::Presence::constrains)
    {
        found.push((at.clone(), presence));
    }
    let mut current = &field.type_ref;
    for _ in 0..=MAX_TYPE_DEPTH {
        match current {
            ResolvedTypeRef::Declared { name } => match &ir.named_type(name).body {
                ResolvedBody::Newtype { of, .. } => current = of,
                ResolvedBody::Struct { fields, .. } => {
                    for member in fields {
                        policy_members(ir, member, &at.child(&member.name), depth + 1, found);
                    }
                    return;
                }
                ResolvedBody::Enum { .. } | ResolvedBody::Union { .. } => return,
            },
            _ => return,
        }
    }
}

/// The `Optional` members of the input — top-level or inside a struct of it — that nothing the
/// command does can read (beyond10x/ess#546, `docs/design/unread-optional-inputs.md`).
///
/// Read, so kept filled, is a member on the path of anything read: by `guards` (the search's
/// own), by any input guard of the command, by an invariant over the input or over a stored field
/// a branch copies it into ([`invariant_reads`]), or by an effect that is not a plain copy —
/// `{input: x, else: …}`, a supplied instance, an input `via`, a converted copy, `each:`, and the
/// filters of `instances:`, `affects:` and row selections. A member the author gave an `example:`
/// is kept as well. A plain copy into a stored, payload or error field is not a read: an absent
/// input copied is an absent field, except by the branch whose own scenario is being built
/// ([`under_test`]): that scenario observes the copy, so the member is sent present there. A later
/// step that reads the stored copy reaches this search as a guard, translated onto the input by the
/// arrangement that needs it.
fn unread_optionals(
    ir: &EssIr,
    command: &ResolvedCommand,
    builder: &Builder<'_>,
    guards: &[&Predicate],
    constrained: &[Vec<Held>],
) -> Vec<FactPath> {
    let mut read = read_paths(guards);
    for guard in guards {
        read.extend(guard.quantified_collections().into_iter().cloned());
    }
    for predicate in builder
        .struct_invariants
        .iter()
        .chain(&entity_constraints(constrained))
    {
        read.extend(predicate.fact_paths().into_iter().cloned());
    }
    for outcome in &command.outcomes {
        command_reads(outcome, &mut read);
    }
    invariant_reads(ir, command, &mut read);
    read.extend(copied_under_test(command));
    read.extend(
        command
            .examples
            .keys()
            .filter_map(|name| FactPath::new(name).ok()),
    );
    builder
        .optionals
        .iter()
        .filter(|optional| {
            !read.iter().any(|path| {
                path.segments().starts_with(optional.segments())
                    || optional.segments().starts_with(path.segments())
            })
        })
        .cloned()
        .collect()
}

thread_local! {
    /// The branch whose own scenario is being built, by command name, with the input paths it
    /// copies ([`under_test`]). `None` outside such a scope: every search then answers for an
    /// arranging step.
    static UNDER_TEST: std::cell::RefCell<Option<(ess_domain::name::QualifiedName, BTreeSet<FactPath>)>> =
        const { std::cell::RefCell::new(None) };
}

/// Holds the scope [`under_test`] opened until dropped, then restores the one before it.
#[must_use = "the scope closes when this is dropped"]
pub(crate) struct UnderTest {
    previous: Option<(ess_domain::name::QualifiedName, BTreeSet<FactPath>)>,
}

impl Drop for UnderTest {
    fn drop(&mut self) {
        let previous = self.previous.take();
        UNDER_TEST.with(|scope| *scope.borrow_mut() = previous);
    }
}

/// Marks `outcome` of `command` as the branch whose own scenario the searches until the returned
/// guard drops are for (beyond10x/ess#546, `docs/design/unread-optional-inputs.md`).
///
/// Within the scope, a search for `command` treats every input path `outcome` copies into a stored
/// field, an event payload or an error payload as read, so an `Optional` member the branch copies
/// is sent present — at a value [`apart`] from the others — and the scenario observes the copy. A
/// search for any other command, the arranging steps of the scenario, is unaffected, and leaves an
/// unread optional absent. Scopes nest; the innermost wins.
pub(crate) fn under_test(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ess_compiler::ir::ResolvedOutcome,
) -> UnderTest {
    let copied = optional_copies(ir, command, outcome);
    let previous = UNDER_TEST.with(|scope| scope.replace(Some((command.name.clone(), copied))));
    UnderTest { previous }
}

/// Whether a scope [`under_test`] opened is open on this thread.
pub(crate) fn under_test_open() -> bool {
    UNDER_TEST.with(|scope| scope.borrow().is_some())
}

/// The input paths the branch under test copies, where it is a branch of `command`; empty
/// otherwise. Part of what a witness search answers, so the memo keys on it as well.
pub(crate) fn copied_under_test(command: &ResolvedCommand) -> BTreeSet<FactPath> {
    UNDER_TEST.with(|scope| {
        scope
            .borrow()
            .as_ref()
            .filter(|(name, _)| *name == command.name)
            .map(|(_, copied)| copied.clone())
            .unwrap_or_default()
    })
}

/// Every input path `outcome` copies — into a stored field of its subject or of a row it affects,
/// an event payload or an error payload — whose input field reaches an `Optional`. A copy of an
/// input with no optional anywhere in it cannot change which members are sent, so it is left out,
/// and the memo keeps answering such a branch's searches from the arranging steps' answers.
fn optional_copies(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ess_compiler::ir::ResolvedOutcome,
) -> BTreeSet<FactPath> {
    use ess_compiler::ir::{ResolvedPayloadField, ResolvedPayloadValue};
    fn sources(fields: &[ResolvedPayloadField], found: &mut BTreeSet<FactPath>) {
        for field in fields {
            match &field.value {
                // ess/31: the element an `{append: …}` stores is a copy of the input, so over a
                // `List<Optional<T>>` the scenario of the branch sends it present
                // (story:a-present-optional-element-is-appended).
                ResolvedPayloadValue::InputField { field, .. }
                | ResolvedPayloadValue::InputOrGenerated { field, .. }
                | ResolvedPayloadValue::Append { field, .. } => {
                    if let Ok(path) = FactPath::new(field) {
                        found.insert(path);
                    }
                }
                ResolvedPayloadValue::Struct { fields } => sources(fields, found),
                _ => {}
            }
        }
    }
    fn optional(ir: &EssIr, type_ref: &ResolvedTypeRef, seen: &mut BTreeSet<String>) -> bool {
        match type_ref {
            ResolvedTypeRef::Optional { .. } => true,
            ResolvedTypeRef::Primitive { .. } => false,
            ResolvedTypeRef::List { of } => optional(ir, of, seen),
            ResolvedTypeRef::Map { value, .. } => optional(ir, value, seen),
            ResolvedTypeRef::Declared { name } => {
                let declared = ir.named_type(name);
                if !seen.insert(declared.name.to_string()) {
                    return false;
                }
                match &declared.body {
                    ResolvedBody::Newtype { of, .. } => optional(ir, of, seen),
                    ResolvedBody::Struct { fields, .. } => fields
                        .iter()
                        .any(|member| optional(ir, &member.type_ref, seen)),
                    ResolvedBody::Enum { .. } | ResolvedBody::Union { .. } => false,
                }
            }
        }
    }
    let mut found = BTreeSet::new();
    sources(&outcome.sets, &mut found);
    sources(&outcome.error_payload, &mut found);
    for payload in &outcome.payload {
        sources(&payload.fields, &mut found);
    }
    for affect in &outcome.affects {
        sources(&affect.sets, &mut found);
    }
    found.retain(|path| {
        path.segments().first().is_some_and(|head| {
            command
                .input
                .iter()
                .find(|field| field.name.as_str() == head.as_str())
                .is_some_and(|field| optional(ir, &field.type_ref, &mut BTreeSet::new()))
        })
    });
    found
}

/// Every input path a branch of `command` copies into a stored field some invariant of that entity
/// or the filter of a view over it reads, or some branch copies onward as a value
/// ([`value_reads`]), into `read`.
///
/// The invariant is checked after every later step, so the copy is what a later step's scenario
/// reads: `any: [state == Paused, not defined(tags)]` beside `sets: {tags: input.tags}` needs `tags`
/// sent, or a resume that keeps them breaks nothing a scenario can see. Unlike
/// [`outcome_constraints`], an invariant that also reads a field the branch does not copy counts.
fn invariant_reads(ir: &EssIr, command: &ResolvedCommand, read: &mut BTreeSet<FactPath>) {
    use ess_compiler::ir::{ResolvedPayloadField, ResolvedPayloadValue};
    fn copies(
        fields: &[ResolvedPayloadField],
        at: Option<&FactPath>,
        found: &mut Vec<(FactPath, FactPath)>,
    ) {
        for field in fields {
            let Ok(target) = FactPath::new(&field.target) else {
                continue;
            };
            let stored = at.map_or_else(|| target.clone(), |at| joined(at, &target));
            match &field.value {
                ResolvedPayloadValue::InputField { field, .. }
                | ResolvedPayloadValue::InputOrGenerated { field, .. } => {
                    if let Ok(input) = FactPath::new(field) {
                        found.push((stored, input));
                    }
                }
                ResolvedPayloadValue::Struct { fields } => copies(fields, Some(&stored), found),
                _ => {}
            }
        }
    }
    for outcome in &command.outcomes {
        let written = outcome
            .subject
            .iter()
            .map(|subject| (&subject.entity, &outcome.sets))
            .chain(
                outcome
                    .affects
                    .iter()
                    .map(|affect| (&affect.entity, &affect.sets)),
            );
        for (entity, sets) in written {
            let mut copied = Vec::new();
            copies(sets, None, &mut copied);
            // A view filtering its rows on the copy reads it as well: a scenario querying that
            // view decides which rows it shows by the value sent.
            let filters = ir
                .views()
                .values()
                .filter(|view| view.source == *entity)
                .filter_map(|view| view.filter.as_ref());
            let predicates = ir
                .entity(entity)
                .invariants
                .iter()
                .map(|invariant| &invariant.predicate)
                .chain(filters);
            for predicate in predicates {
                for path in predicate.fact_paths() {
                    for (stored, input) in &copied {
                        if path.segments().starts_with(stored.segments())
                            || stored.segments().starts_with(path.segments())
                        {
                            read.insert(input.clone());
                        }
                    }
                }
            }
            // A stored reference a command reads its related row through, `when_related:
            // {via: <field>}`, decides that command's branches, held-state refusals included.
            for (stored, input) in &copied {
                if references(ir, entity)
                    .any(|field| stored.segments().first().map(String::as_str) == Some(field))
                {
                    read.insert(input.clone());
                }
            }
            // A stored field another branch copies as a value — `{related: …}` through it or of
            // it, a selected row's or a head's field, `subject.<field>`, `{changed: <field>}` — is
            // what that branch's scenario observes: left absent on every row, a target copying it
            // from another row, or from none, answers alike.
            let valued = value_reads(ir, entity);
            for (stored, input) in &copied {
                if stored
                    .segments()
                    .first()
                    .is_some_and(|head| valued.contains(head.as_str()))
                {
                    read.insert(input.clone());
                }
            }
        }
    }
}

/// The stored fields of `entity` some branch reads as a value: through or of a `{related: …}`
/// read, as the field of a selected row or an ordered head, as `subject.<field>` or as
/// `{changed: <field>}`. Each is copied onward, so its scenario tells the rows apart by it.
fn value_reads<'ir>(ir: &'ir EssIr, entity: &EntityHandle) -> BTreeSet<&'ir str> {
    use ess_compiler::ir::{ResolvedPayloadField, ResolvedPayloadValue, ResolvedRelatedVia};
    fn walk<'ir>(
        fields: &'ir [ResolvedPayloadField],
        subjects: &[&EntityHandle],
        entity: &EntityHandle,
        found: &mut BTreeSet<&'ir str>,
    ) {
        let addressed = subjects.contains(&entity);
        for field in fields {
            match &field.value {
                ResolvedPayloadValue::RelatedField {
                    via,
                    through,
                    entity: last,
                    field,
                    ..
                } => {
                    if let ResolvedRelatedVia::Subject { field, .. } = via {
                        if addressed {
                            found.insert(field.as_str());
                        }
                    }
                    for hop in through {
                        if hop.entity == *entity {
                            found.insert(hop.field.as_str());
                        }
                    }
                    if last == entity {
                        found.insert(field.as_str());
                    }
                }
                ResolvedPayloadValue::RelatedSelection {
                    selection, field, ..
                }
                | ResolvedPayloadValue::RelatedHead {
                    selection, field, ..
                } => {
                    if selection.entity == *entity {
                        found.insert(field.as_str());
                    }
                }
                ResolvedPayloadValue::SubjectField { field, .. }
                | ResolvedPayloadValue::ChangedField { field, .. } => {
                    if addressed {
                        found.insert(field.as_str());
                    }
                }
                ResolvedPayloadValue::Struct { fields } => walk(fields, subjects, entity, found),
                _ => {}
            }
        }
    }
    let mut found = BTreeSet::new();
    for outcome in ir.commands().values().flat_map(|command| &command.outcomes) {
        let subject: Vec<&EntityHandle> = outcome.subject.iter().map(|it| &it.entity).collect();
        walk(&outcome.sets, &subject, entity, &mut found);
        walk(&outcome.error_payload, &subject, entity, &mut found);
        for payload in &outcome.payload {
            walk(&payload.fields, &subject, entity, &mut found);
        }
        for affect in &outcome.affects {
            let mut both = subject.clone();
            both.push(&affect.entity);
            walk(&affect.sets, &both, entity, &mut found);
        }
    }
    found
}

/// The stored fields of `entity` a command addressing it reads a related row through.
fn references<'ir>(ir: &'ir EssIr, entity: &'ir EntityHandle) -> impl Iterator<Item = &'ir str> {
    use ess_compiler::ir::{ResolvedCondition, ResolvedRelatedVia};
    ir.commands()
        .values()
        .filter(move |command| {
            command.outcomes.iter().any(|outcome| {
                outcome
                    .subject
                    .as_ref()
                    .is_some_and(|subject| subject.entity == *entity)
            })
        })
        .flat_map(|command| &command.outcomes)
        .filter_map(|outcome| match &outcome.condition {
            ResolvedCondition::Related {
                via: ResolvedRelatedVia::Subject { field, .. },
                ..
            } => Some(field.as_str()),
            _ => None,
        })
}

/// Every input path `outcome` reads other than by a plain copy, into `read`.
///
/// A predicate that may mix stored fields with input reads — a filter, a stored-field or related
/// guard — contributes each path both as written and with a leading `input` segment removed. That
/// over-approximates: a stored field spelled like an input keeps the input filled, which is what
/// it always was.
#[allow(clippy::too_many_lines)]
fn command_reads(outcome: &ess_compiler::ir::ResolvedOutcome, read: &mut BTreeSet<FactPath>) {
    use ess_compiler::ir::{
        ResolvedCondition, ResolvedInstance, ResolvedPayloadField, ResolvedPayloadValue,
        ResolvedRelatedVia, ResolvedRowSetTest,
    };
    fn mixed(predicate: &Predicate, read: &mut BTreeSet<FactPath>) {
        for path in predicate.fact_paths() {
            read.insert(path.clone());
            if let Some(("input", rest)) = path
                .segments()
                .split_first()
                .map(|(head, rest)| (head.as_str(), rest))
            {
                if !rest.is_empty() {
                    read.insert(FactPath::from_segments(rest));
                }
            }
        }
        for over in predicate.quantified_collections() {
            read.insert(over.clone());
        }
    }
    fn named(field: &str, read: &mut BTreeSet<FactPath>) {
        if let Ok(path) = FactPath::new(field) {
            read.insert(path);
        }
    }
    fn via(via: &ResolvedRelatedVia, read: &mut BTreeSet<FactPath>) {
        if let ResolvedRelatedVia::Input { field, .. } = via {
            named(field, read);
        }
    }
    fn values(fields: &[ResolvedPayloadField], read: &mut BTreeSet<FactPath>) {
        for field in fields {
            match &field.value {
                ResolvedPayloadValue::InputField { field: source, .. } => {
                    if field.conversion.is_some() {
                        named(source, read);
                    }
                }
                ResolvedPayloadValue::InputOrGenerated {
                    field: source,
                    otherwise,
                    ..
                } => {
                    named(source, read);
                    if let Some(input) = otherwise.as_ref().and_then(|o| o.input()) {
                        named(&input.field, read);
                    }
                }
                ResolvedPayloadValue::RelatedField { via: from, .. }
                | ResolvedPayloadValue::RelatedState { via: from, .. } => via(from, read),
                ResolvedPayloadValue::RelatedSelection { selection, .. } => {
                    mixed(&selection.filter, read);
                }
                ResolvedPayloadValue::Struct { fields } => values(fields, read),
                _ => {}
            }
        }
    }
    if let Some(predicate) = input_guard(outcome) {
        mixed(predicate, read);
    }
    match &outcome.condition {
        ResolvedCondition::SubjectPredicate { predicate, .. } => mixed(predicate, read),
        ResolvedCondition::Related { via: from, .. } => {
            via(from, read);
            // From ess/28 every row an `all:` branch lists, each with its own predicate.
            for (from, _, predicate) in outcome.condition.related_predicates() {
                via(from, read);
                mixed(predicate, read);
            }
        }
        ResolvedCondition::RelatedSet {
            selection,
            test,
            input,
        } => {
            mixed(&selection.filter, read);
            if let ResolvedRowSetTest::Forall(predicate) = test {
                mixed(predicate, read);
            }
            if let Some(predicate) = input {
                mixed(predicate, read);
            }
        }
        _ => {}
    }
    for subject in outcome
        .subject
        .iter()
        .chain(outcome.replays.as_ref().map(|replay| &replay.subject))
    {
        if let ResolvedInstance::Supplied { field } = &subject.instance {
            named(&field.name, read);
        }
    }
    values(&outcome.sets, read);
    values(&outcome.error_payload, read);
    for payload in &outcome.payload {
        values(&payload.fields, read);
    }
    if let Some(instances) = &outcome.instances {
        mixed(&instances.filter, read);
    }
    for affect in &outcome.affects {
        values(&affect.sets, read);
        if let Some(filter) = &affect.filter {
            mixed(filter, read);
        }
        if let Some(each) = &affect.each {
            named(&each.list, read);
        }
    }
}

/// The base, then the distinct candidates the ladders describe, then each omission alone — at most
/// [`MAX_CANDIDATES`] in all.
fn enumerate(
    builder: &mut Builder<'_>,
    command: &ResolvedCommand,
    ladders: &[(FactPath, Vec<Choice>)],
    omitted: &[FactPath],
    presence_omits: &BTreeMap<FactPath, Choice>,
) -> Result<Vec<BTreeMap<String, Node>>, WitnessGap> {
    let total = product(ladders);
    let reserved = if total <= MAX_CANDIDATES {
        0
    } else {
        omitted.len()
    };
    let enumerated = MAX_CANDIDATES.saturating_sub(reserved).max(1);

    let mut inputs = Vec::new();
    for input in paired(builder, command, &BTreeMap::new(), presence_omits)? {
        if !inputs.contains(&input) {
            inputs.push(input);
        }
    }
    let mut index = 1;
    while index < total
        && inputs.len() < enumerated
        && index < MAX_CANDIDATES.saturating_mul(MAX_ENUMERATED_PER_CANDIDATE)
    {
        let mut overrides = BTreeMap::new();
        let mut remaining = index;
        for (path, alternatives) in ladders {
            let radix = alternatives.len() + 1;
            let chosen = remaining % radix;
            remaining /= radix;
            if chosen > 0 {
                overrides.insert(path.clone(), alternatives[chosen - 1].clone());
            }
        }
        // A choice no build reads leaves the input of the index without it, a smaller index already
        // walked, whose pair is in `inputs` already: building it again would add nothing.
        if shadowed(builder, &overrides) {
            index += 1;
            continue;
        }
        for input in paired(builder, command, &overrides, presence_omits)? {
            if !inputs.contains(&input) {
                inputs.push(input);
            }
        }
        index += 1;
    }
    for path in omitted {
        if inputs.len() >= MAX_CANDIDATES {
            break;
        }
        let overrides = BTreeMap::from([(path.clone(), Choice::Omit)]);
        for input in paired(builder, command, &overrides, presence_omits)? {
            if !inputs.contains(&input) {
                inputs.push(input);
            }
        }
    }
    // A pair can overshoot the bound by one; the absent half of a pair always comes first.
    inputs.truncate(MAX_CANDIDATES);
    Ok(inputs)
}

/// Whether `overrides` holds a choice that no build reads, so the input is the one built without
/// it ([`enumerate`]). Such a choice lies under one of these:
///
/// - a list a guard reads into ([`Builder::lists`]) that the candidate builds empty: `overrides`
///   gives it no `Elements` or `Keyed` choice and [`repair`] fixed no length for it. Its element is
///   built and dropped, and every leaf it records was recorded by the base already.
/// - an `Optional` member that `overrides` leaves out or sends as `null`, which is never built.
///
/// A `Keyed` choice is never counted as unread, because building it may fail where leaving it
/// out does not.
fn shadowed(builder: &Builder<'_>, overrides: &BTreeMap<FactPath, Choice>) -> bool {
    let inside = |path: &FactPath, above: &FactPath| {
        path.segments().len() > above.segments().len()
            && path.segments().starts_with(above.segments())
    };
    let empty = |list: &FactPath| {
        !matches!(
            overrides.get(list),
            Some(Choice::Elements(_) | Choice::Keyed(_))
        ) && !matches!(builder.fixed.get(list), Some(Choice::Elements(_)))
    };
    overrides.iter().any(|(path, choice)| {
        !matches!(choice, Choice::Keyed(_))
            && (builder
                .lists
                .iter()
                .any(|list| inside(path, list) && empty(list))
                || overrides.iter().any(|(above, held)| {
                    matches!(held, Choice::Omit | Choice::Null)
                        && builder.optionals.contains(above)
                        && inside(path, above)
                }))
    })
}

/// One candidate as `overrides` describe it: first with every presence-policy member left out
/// where `overrides` does not name it, then as written. The same single input when there is
/// nothing to leave out, so a model without a policy keeps exactly the candidates it had.
fn paired(
    builder: &mut Builder<'_>,
    command: &ResolvedCommand,
    overrides: &BTreeMap<FactPath, Choice>,
    presence_omits: &BTreeMap<FactPath, Choice>,
) -> Result<Vec<BTreeMap<String, Node>>, WitnessGap> {
    let written = builder.input(command, overrides)?;
    if presence_omits
        .keys()
        .all(|path| overrides.contains_key(path))
    {
        return Ok(vec![written]);
    }
    let mut omitting = presence_omits.clone();
    omitting.extend(
        overrides
            .iter()
            .map(|(path, choice)| (path.clone(), choice.clone())),
    );
    let absent = builder.input(command, &omitting)?;
    Ok(if absent == written {
        vec![written]
    } else {
        vec![absent, written]
    })
}

/// What a candidate puts in place of the base witness, by path.
type Overrides = BTreeMap<FactPath, Choice>;
/// A sub-predicate [`Directed`] still has to decide, and the truth wanted of it.
type Pending<'a> = (&'a Predicate, bool);

/// What one branch of [`Directed`]'s search came to.
enum Found {
    /// The overrides meeting every wanted truth.
    Solved(Overrides),
    /// No assignment under this branch; the next one may have one.
    Failed,
    /// The part of the goal at this depth of `later` has no assignment, whatever was chosen
    /// since it was split off; nothing chosen after the split is tried again.
    Dead(usize),
}
/// Atoms' indexes and the truth wanted of each.
type Truths = Vec<(usize, bool)>;

/// Appends each of `solved` as [`paired`] spells it, skipping inputs already in `inputs`, at most
/// [`MAX_CANDIDATES`] of them.
fn extend_paired(
    builder: &mut Builder<'_>,
    command: &ResolvedCommand,
    solved: &[Overrides],
    presence_omits: &BTreeMap<FactPath, Choice>,
    inputs: &mut Vec<BTreeMap<String, Node>>,
) -> Result<(), WitnessGap> {
    let limit = inputs.len().saturating_add(MAX_CANDIDATES);
    for overrides in solved {
        for input in paired(builder, command, overrides, presence_omits)? {
            if !inputs.contains(&input) {
                inputs.push(input);
            }
        }
    }
    inputs.truncate(limit);
    Ok(())
}

/// Candidates solved for what a guard's branches need, rather than walked in path order.
///
/// Each atom under a guard's connectives reads some ladders. Ladders an atom reads together
/// (`w.hi > w.lo`) form one group; an atom reading one path (`a > 10`) has a group of its own. A
/// goal is a set of truth values wanted of some sub-predicates; it is broken down to truth values
/// of atoms, and each group is then searched on its own, base first, for the first combination of
/// its alternatives that gives its atoms those values. So a conjunction of seven comparisons is one
/// search per field, not the 128th of 2^7 assignments, and the result does not depend on how the
/// inputs are named.
///
/// The goals, in order: each guard satisfied with every other refuted, then satisfied alone, then
/// refuted; every guard refuted; then, for each connective of two or more children, each child
/// deciding alone against the others (the rows a connective mutant is killed by), and every child
/// deciding alike — each with the guard satisfied, refuted, and either way.
///
/// The limits are the ladders' and the bound's: a group is searched over at most
/// [`MAX_CANDIDATES`] × [`MAX_ENUMERATED_PER_CANDIDATE`] combinations, a goal gives up after
/// [`MAX_CANDIDATES`] breakdowns, and at most [`MAX_CANDIDATES`] candidates are solved. A value no
/// ladder holds (`amount > 0.1 and amount < 0.2`) is not found here; [`candidates_between`] finds
/// it. A field compared only with other fields writes no literal, so its ladder is 0 and -1 beside
/// its base: a strict chain over four such fields has no solution here.
struct Directed<'a, 'ir> {
    builder: &'a mut Builder<'ir>,
    command: &'a ResolvedCommand,
    guards: &'a [&'a Predicate],
    /// The distinct atoms under the guards' connectives.
    atoms: Vec<&'a Predicate>,
    /// Ladder paths atoms read together, each with its alternatives.
    groups: Vec<Vec<(FactPath, Vec<Choice>)>>,
    /// The group each atom reads, or `None` for an atom no ladder varies.
    reads: Vec<Option<usize>>,
    /// Each atom's decision at a group's combination (`None`: undecided), filled on demand. The
    /// base, combination 0, is one entry for every group; at any other combination only the
    /// group's own atoms are decided, the only ones a caller reads there.
    truths: BTreeMap<(usize, usize), Vec<Option<bool>>>,
    /// The input with no override and its facts (`None`: refused), built at the first decision:
    /// what a combination that only sets leaves is decided against ([`Self::truths`]).
    base: Option<(BTreeMap<String, Node>, Option<crate::input::InputFacts<'a>>)>,
    /// What the input's declared types answer about each path a decision reads, shared by every
    /// combination ([`crate::input::Declared`]).
    types: crate::input::Declared,
    /// Whether some combination of a group decides these of its atoms as wanted, filled on demand.
    feasible: BTreeMap<(Option<usize>, Truths), bool>,
    /// Whether an atom has one truth beside these truths of its group ([`Self::determined`]),
    /// filled on demand.
    determined: BTreeMap<(usize, Truths), bool>,
    /// The steps the goal being solved may still take ([`MAX_DIRECTED_STEPS`]).
    steps: usize,
    /// Which goals are solved for.
    wanted: Goals,
}

/// How many steps the guard-directed search takes for one goal before giving it up: one per truth
/// value a goal is broken down to. Refuting a conjunction is a choice of which conjunct is false,
/// so a goal refuting many guards branches once per guard; this bounds the work, pruned branches
/// included, as [`MAX_CANDIDATES`] bounds the candidates.
pub const MAX_DIRECTED_STEPS: usize = MAX_CANDIDATES * MAX_ENUMERATED_PER_CANDIDATE;

impl<'a, 'ir> Directed<'a, 'ir> {
    fn new(
        builder: &'a mut Builder<'ir>,
        command: &'a ResolvedCommand,
        guards: &'a [&'a Predicate],
        ladders: &[(FactPath, Vec<Choice>)],
        wanted: Goals,
    ) -> Self {
        let mut atoms: Vec<&Predicate> = Vec::new();
        for guard in guards {
            for atom in guard_atoms(guard) {
                if !atoms.contains(&atom) {
                    atoms.push(atom);
                }
            }
        }
        // One entry per path: an optional read by a comparison and by `defined` has two ladders.
        let mut options: Vec<(FactPath, Vec<Choice>)> = Vec::new();
        for (path, alternatives) in ladders {
            let at = if let Some(at) = options.iter().position(|(known, _)| known == path) {
                at
            } else {
                options.push((path.clone(), Vec::new()));
                options.len() - 1
            };
            for choice in alternatives {
                if !options[at].1.contains(choice) {
                    options[at].1.push(choice.clone());
                }
            }
        }
        // A path read at, under or above a varied one reads what that ladder varies.
        let related = |read: &FactPath, varied: &FactPath| {
            read.segments().starts_with(varied.segments())
                || varied.segments().starts_with(read.segments())
        };
        let involved: Vec<Vec<usize>> = atoms
            .iter()
            .map(|atom| {
                let reads = atom.fact_paths();
                (0..options.len())
                    .filter(|at| reads.iter().any(|read| related(read, &options[*at].0)))
                    .collect()
            })
            .collect();
        // Every ladder starts in a group of its own; an atom reading several joins theirs.
        let mut label: Vec<usize> = (0..options.len()).collect();
        for paths in &involved {
            let joined: Vec<usize> = paths.iter().map(|at| label[*at]).collect();
            if let Some(lowest) = joined.iter().copied().min() {
                for held in &mut label {
                    if joined.contains(held) {
                        *held = lowest;
                    }
                }
            }
        }
        let mut labels: Vec<usize> = Vec::new();
        let mut groups: Vec<Vec<(FactPath, Vec<Choice>)>> = Vec::new();
        for (at, option) in options.into_iter().enumerate() {
            if let Some(group) = labels.iter().position(|known| *known == label[at]) {
                groups[group].push(option);
            } else {
                labels.push(label[at]);
                groups.push(vec![option]);
            }
        }
        let reads = involved
            .iter()
            .map(|paths| {
                let first = label[*paths.first()?];
                labels.iter().position(|known| *known == first)
            })
            .collect();
        Self {
            builder,
            command,
            guards,
            atoms,
            groups,
            reads,
            truths: BTreeMap::new(),
            base: None,
            types: crate::input::Declared::default(),
            feasible: BTreeMap::new(),
            determined: BTreeMap::new(),
            steps: MAX_DIRECTED_STEPS,
            wanted,
        }
    }

    /// The solved override sets, distinct, at most [`MAX_CANDIDATES`] of them, and how many goals
    /// were given up at [`MAX_DIRECTED_STEPS`] rather than found to have no solution.
    fn solve(mut self) -> Result<(Vec<Overrides>, usize), WitnessGap> {
        let mut solved: Vec<Overrides> = Vec::new();
        let mut cut = 0;
        for goal in self.goals() {
            if solved.len() >= MAX_CANDIDATES {
                break;
            }
            let mut budget = MAX_CANDIDATES;
            self.steps = MAX_DIRECTED_STEPS;
            let found = self.search(goal, Vec::new(), &mut BTreeMap::new(), &mut budget)?;
            if self.steps == 0 {
                cut += 1;
            }
            if let Found::Solved(overrides) = found {
                if !solved.contains(&overrides) {
                    solved.push(overrides);
                }
            }
        }
        Ok((solved, cut))
    }

    fn goals(&self) -> Vec<Vec<(&'a Predicate, bool)>> {
        let guards = self.guards;
        if self.wanted == Goals::Satisfied {
            return guards.iter().map(|guard| vec![(*guard, true)]).collect();
        }
        let mut goals = Vec::new();
        for (at, guard) in guards.iter().enumerate() {
            let mut only = vec![(*guard, true)];
            only.extend(
                guards
                    .iter()
                    .enumerate()
                    .filter(|(other, _)| *other != at)
                    .map(|(_, other)| (*other, false)),
            );
            goals.push(only);
            goals.push(vec![(*guard, true)]);
            goals.push(vec![(*guard, false)]);
        }
        goals.push(guards.iter().map(|guard| (*guard, false)).collect());
        for guard in guards {
            for children in connectives(guard) {
                let mut rows = Vec::new();
                for alone in [true, false] {
                    for at in 0..children.len() {
                        rows.push(
                            children
                                .iter()
                                .enumerate()
                                .map(|(other, child)| (child, (other == at) == alone))
                                .collect::<Vec<_>>(),
                        );
                    }
                    rows.push(children.iter().map(|child| (child, alone)).collect());
                }
                for row in rows {
                    for context in [Some(true), Some(false), None] {
                        let mut goal = row.clone();
                        goal.extend(context.map(|wanted| (*guard, wanted)));
                        goals.push(goal);
                    }
                }
            }
        }
        goals
    }

    /// The first override set meeting every wanted truth in `pending`, in each part of `later`
    /// and in `wanted`.
    ///
    /// `later` holds the parts of a goal split off by [`Self::branch`], which read no group
    /// `pending` reads; each is searched once `pending` is met.
    fn search(
        &mut self,
        mut pending: Vec<Pending<'a>>,
        later: Vec<Vec<Pending<'a>>>,
        wanted: &mut BTreeMap<usize, bool>,
        budget: &mut usize,
    ) -> Result<Found, WitnessGap> {
        if *budget == 0 || self.steps == 0 {
            return Ok(Found::Failed);
        }
        self.steps -= 1;
        STEPS.with(|steps| steps.set(steps.get().saturating_add(1)));
        let mut assigned = Vec::new();
        let found = match self.settle(&mut pending, wanted, &mut assigned) {
            Ok(true) => self.branch(pending, later, wanted, budget),
            Ok(false) => Ok(Found::Failed),
            Err(gap) => Err(gap),
        };
        for at in assigned {
            wanted.remove(&at);
        }
        found
    }

    /// The last pending connective tried one child at a time, or, with nothing pending, the next
    /// part of `later` searched, or, with nothing left at all, the assignment checked.
    /// [`Self::settle`] has left only connectives that branch.
    ///
    /// Where the pending connectives fall into parts that read no group in common, each part is
    /// searched on its own: the one holding the last connective first, the others after it, in
    /// `later`. No choice in one part changes whether another can be met, so a part with no
    /// solution fails the goal at once ([`Found::Dead`]) instead of being searched again under
    /// every choice made before it. Each part is still searched in the order it always was, so
    /// the assignment found is the one found before, only reached without that repetition.
    ///
    /// Where they make one part only through a group no goal has decided, each way that group can
    /// decide the atoms of it they read is searched in turn ([`Self::cases`]), and within a case
    /// they fall apart again. That reorders the search, so the assignment found there may be
    /// another one meeting the same goal.
    fn branch(
        &mut self,
        mut pending: Vec<Pending<'a>>,
        mut later: Vec<Vec<Pending<'a>>>,
        wanted: &mut BTreeMap<usize, bool>,
        budget: &mut usize,
    ) -> Result<Found, WitnessGap> {
        if pending.is_empty() {
            if let Some(next) = later.pop() {
                let level = later.len();
                return Ok(match self.search(next, later, wanted, budget)? {
                    Found::Failed => Found::Dead(level),
                    found => found,
                });
            }
            *budget -= 1;
            return Ok(match self.check(wanted)? {
                Some(overrides) => Found::Solved(overrides),
                None => Found::Failed,
            });
        }
        let mut parts = self.parts(&pending, wanted, None)?;
        if parts.len() > 1 {
            let base = later.len();
            let first = parts.pop().unwrap_or_default();
            later.extend(parts);
            return Ok(match self.search(first, later, wanted, budget)? {
                Found::Dead(level) if level >= base => Found::Failed,
                found => found,
            });
        }
        if let Some(cases) = self.cases(&pending, wanted)? {
            for case in cases {
                let mut added = Vec::new();
                for (at, value) in case {
                    if wanted.insert(at, value).is_none() {
                        added.push(at);
                    }
                }
                let found = self.search(pending.clone(), later.clone(), wanted, budget);
                for at in added {
                    wanted.remove(&at);
                }
                match found? {
                    Found::Failed => {}
                    found => return Ok(found),
                }
            }
            return Ok(Found::Failed);
        }
        let Some((predicate, value)) = pending.pop() else {
            return Ok(Found::Failed);
        };
        let (Predicate::All(children) | Predicate::Any(children)) = predicate else {
            return Ok(Found::Failed);
        };
        for child in children {
            let mut next = pending.clone();
            next.push((child, value));
            match self.search(next, later.clone(), wanted, budget)? {
                Found::Failed => {}
                found => return Ok(found),
            }
        }
        Ok(Found::Failed)
    }

    /// `pending` split into parts no two of which read a group in common, each in its order in
    /// `pending`, the part holding the last connective last and the rest by their last connective.
    ///
    /// An atom `wanted` already decides ([`Self::determined`]) joins nothing: a part meets it or
    /// contradicts it whatever another part chooses, and meeting it narrows its group to nothing
    /// it was not narrowed to already. So one input every guard reads — `k == true` in each, or
    /// `k > 0` in each beside a target wanting `k > 5` — joins them only until a goal decides it,
    /// and the guards it joined are searched apart again from there.
    ///
    /// With `without`, that group's atoms join nothing either: the parts [`Self::cases`] would
    /// leave once each case has decided them.
    fn parts(
        &mut self,
        pending: &[Pending<'a>],
        wanted: &BTreeMap<usize, bool>,
        without: Option<usize>,
    ) -> Result<Vec<Vec<Pending<'a>>>, WitnessGap> {
        let mut reads: Vec<BTreeSet<usize>> = Vec::with_capacity(pending.len());
        for (predicate, _) in pending {
            let mut read = BTreeSet::new();
            for atom in guard_atoms(predicate) {
                match self.atoms.iter().position(|known| *known == atom) {
                    None => {
                        read.insert(usize::MAX);
                    }
                    Some(at) if without.is_some() && self.reads[at] == without => {}
                    Some(at) if self.determined(at, wanted)? => {}
                    Some(at) => {
                        read.insert(self.reads[at].unwrap_or(usize::MAX - 1));
                    }
                }
            }
            reads.push(read);
        }
        let mut label: Vec<usize> = (0..pending.len()).collect();
        for at in 0..pending.len() {
            for other in 0..at {
                if label[at] != label[other] && !reads[at].is_disjoint(&reads[other]) {
                    let (from, to) = (label[at].max(label[other]), label[at].min(label[other]));
                    for held in &mut label {
                        if *held == from {
                            *held = to;
                        }
                    }
                }
            }
        }
        // Each part with the position of its last connective, which orders the parts.
        let mut parts: Vec<(usize, usize, Vec<Pending<'a>>)> = Vec::new();
        for (at, item) in pending.iter().enumerate() {
            if let Some(part) = parts.iter_mut().find(|(known, _, _)| *known == label[at]) {
                part.1 = at;
                part.2.push(*item);
            } else {
                parts.push((label[at], at, vec![*item]));
            }
        }
        parts.sort_by_key(|(_, last, _)| *last);
        Ok(parts.into_iter().map(|(_, _, items)| items).collect())
    }

    /// Where `pending` is one part only through a group no goal has decided, the ways that group
    /// can decide the atoms of it `pending` reads, each a case [`Self::branch`] searches with
    /// those truths wanted; `None` where no group does that.
    ///
    /// A guard reading one input every other guard reads — `m == true or not (m == true)` beside
    /// each — joins them into one part whether or not a goal ever needs `m`, and refuting the
    /// last of them would otherwise be searched again under every way of refuting each before it.
    /// Fixing `m` per case leaves parts [`Self::parts`] searches apart.
    ///
    /// The group is the one most connectives read, the lowest first among equals, among those
    /// whose cases split `pending`. The cases are the distinct truths of its atoms at its
    /// combinations meeting `wanted`, base first, so every assignment `check` admits falls in
    /// exactly one of them. A group with a combination leaving one of those atoms undecided, or
    /// with more than [`MAX_ENUMERATED_PER_CANDIDATE`] cases, is not split on.
    fn cases(
        &mut self,
        pending: &[Pending<'a>],
        wanted: &BTreeMap<usize, bool>,
    ) -> Result<Option<Vec<Truths>>, WitnessGap> {
        if pending.len() < 2 {
            return Ok(None);
        }
        // Per group: how many connectives read an undecided atom of it, and those atoms.
        let mut readers: BTreeMap<usize, (usize, BTreeSet<usize>)> = BTreeMap::new();
        for (predicate, _) in pending {
            let mut counted = BTreeSet::new();
            for atom in guard_atoms(predicate) {
                let Some(at) = self.atoms.iter().position(|known| *known == atom) else {
                    continue;
                };
                let Some(group) = self.reads[at] else {
                    continue;
                };
                if self.determined(at, wanted)? {
                    continue;
                }
                let entry = readers.entry(group).or_default();
                entry.1.insert(at);
                if counted.insert(group) {
                    entry.0 += 1;
                }
            }
        }
        let mut shared: Vec<(usize, usize)> = readers
            .iter()
            .filter(|(_, (count, _))| *count > 1)
            .map(|(group, (count, _))| (*group, *count))
            .collect();
        shared.sort_by_key(|(group, count)| (std::cmp::Reverse(*count), *group));
        for (group, _) in shared {
            if self.parts(pending, wanted, Some(group))?.len() < 2 {
                continue;
            }
            let atoms: Vec<usize> = readers[&group].1.iter().copied().collect();
            let key: Truths = wanted
                .iter()
                .filter(|(known, _)| self.reads[**known] == Some(group))
                .map(|(known, value)| (*known, *value))
                .collect();
            let combinations = product(&self.groups[group])
                .min(MAX_CANDIDATES.saturating_mul(MAX_ENUMERATED_PER_CANDIDATE));
            let mut cases: Vec<Truths> = Vec::new();
            let mut whole = true;
            for combination in 0..combinations {
                let truths = self.truths(Some(group), combination)?;
                if !key
                    .iter()
                    .all(|(known, value)| truths[*known] == Some(*value))
                {
                    continue;
                }
                let Some(case) = atoms
                    .iter()
                    .map(|at| truths[*at].map(|value| (*at, value)))
                    .collect::<Option<Truths>>()
                else {
                    whole = false;
                    break;
                };
                if !cases.contains(&case) {
                    cases.push(case);
                }
            }
            if whole && cases.len() > 1 && cases.len() <= MAX_ENUMERATED_PER_CANDIDATE {
                return Ok(Some(cases));
            }
        }
        Ok(None)
    }

    /// Whether atom `at` has one truth beside `wanted`: wanted itself, or decided alike by every
    /// combination of its group that meets what `wanted` asks of that group, of which there is at
    /// least one. Undecided at one of them counts as another truth, so wanting the atom's truth
    /// later never narrows the combinations its group may take.
    fn determined(
        &mut self,
        at: usize,
        wanted: &BTreeMap<usize, bool>,
    ) -> Result<bool, WitnessGap> {
        if wanted.contains_key(&at) {
            return Ok(true);
        }
        let group = self.reads[at];
        let key: Truths = wanted
            .iter()
            .filter(|(known, _)| self.reads[**known] == group)
            .map(|(known, value)| (*known, *value))
            .collect();
        if let Some(known) = self.determined.get(&(at, key.clone())) {
            return Ok(*known);
        }
        let combinations = group.map_or(1, |group| {
            product(&self.groups[group])
                .min(MAX_CANDIDATES.saturating_mul(MAX_ENUMERATED_PER_CANDIDATE))
        });
        let mut seen: Option<Option<bool>> = None;
        let mut alike = true;
        for combination in 0..combinations {
            let truths = self.truths(group, combination)?;
            if !key
                .iter()
                .all(|(known, value)| truths[*known] == Some(*value))
            {
                continue;
            }
            match seen {
                None => seen = Some(truths[at]),
                Some(held) if held == truths[at] => {}
                Some(_) => {
                    alike = false;
                    break;
                }
            }
        }
        let decided = alike && matches!(seen, Some(Some(_)));
        self.determined.insert((at, key), decided);
        Ok(decided)
    }

    /// Everything pending that does not branch, decided where it stands: a connective that
    /// requires every child is replaced by its children, a negation by its inner predicate, and an
    /// atom's truth is added to `wanted` (its index to `assigned`) and taken off `pending`.
    /// `false` where a truth contradicts one already wanted, or where no combination of the
    /// atom's group gives it beside the truths already wanted of that group.
    ///
    /// The connectives that branch keep their order, so the assignments are tried in the order
    /// they always were and the first one that `check` admits is the one found before. What
    /// changes is when a contradiction is seen: an atom deep in `pending` — the target guard's,
    /// which [`Self::goals`] lists first — is decided before any branch, rather than after every
    /// branch above it has been tried both ways.
    ///
    /// Then each connective that branches is looked ahead into: one none of whose children can
    /// still hold is `false` now, and one with a single child that can, an atom, is replaced by
    /// it. A child that cannot hold beside `wanted` cannot hold beside more, so neither removes an
    /// assignment `check` would admit or changes the order of the rest.
    fn settle(
        &mut self,
        pending: &mut Vec<(&'a Predicate, bool)>,
        wanted: &mut BTreeMap<usize, bool>,
        assigned: &mut Vec<usize>,
    ) -> Result<bool, WitnessGap> {
        loop {
            if !self.settle_once(pending, wanted, assigned)? {
                return Ok(false);
            }
            let mut forced = false;
            for item in pending.iter_mut() {
                let (predicate, value) = *item;
                let (Predicate::All(children) | Predicate::Any(children)) = predicate else {
                    continue;
                };
                let mut met = None;
                for child in children {
                    if self.entailed(child, value, wanted)? {
                        met = Some(child);
                        break;
                    }
                }
                if let Some(child) = met {
                    *item = (child, value);
                    forced = true;
                    continue;
                }
                let mut viable = Vec::new();
                for child in children {
                    if self.may_hold(child, value, wanted)? {
                        viable.push(child);
                    }
                }
                match viable.as_slice() {
                    [] => return Ok(false),
                    [only] if self.literal(only, value).is_some() => {
                        *item = (*only, value);
                        forced = true;
                    }
                    _ => {}
                }
            }
            if !forced {
                return Ok(true);
            }
        }
    }

    /// `predicate` under its negations, where that is an atom: the atom's index and the truth
    /// wanted of it.
    fn literal(&self, mut predicate: &Predicate, mut value: bool) -> Option<(usize, bool)> {
        while let Predicate::Not(inner) = predicate {
            predicate = inner;
            value = !value;
        }
        if matches!(predicate, Predicate::All(_) | Predicate::Any(_)) {
            return None;
        }
        let index = self.atoms.iter().position(|known| *known == predicate)?;
        Some((index, value))
    }

    /// `false` only where `predicate` decided as `value` is an atom's truth that contradicts
    /// `wanted` or that no combination of its group gives beside it; a connective may hold.
    fn may_hold(
        &mut self,
        predicate: &Predicate,
        value: bool,
        wanted: &mut BTreeMap<usize, bool>,
    ) -> Result<bool, WitnessGap> {
        let mut inner = predicate;
        while let Predicate::Not(next) = inner {
            inner = next;
        }
        if matches!(inner, Predicate::All(_) | Predicate::Any(_)) {
            return Ok(true);
        }
        let Some((index, value)) = self.literal(predicate, value) else {
            return Ok(false);
        };
        if let Some(held) = wanted.get(&index) {
            return Ok(*held == value);
        }
        wanted.insert(index, value);
        let met = self.meets(self.reads[index], wanted);
        wanted.remove(&index);
        met
    }

    /// Whether `predicate`, an atom under its negations, already decides as `value` beside
    /// `wanted`: that truth is wanted, or its group can give it there and cannot give the other.
    /// A connective one such child decides needs nothing more, so [`Self::settle`] replaces it by
    /// that child rather than branching on children that would only add truths to meet.
    fn entailed(
        &mut self,
        predicate: &Predicate,
        value: bool,
        wanted: &mut BTreeMap<usize, bool>,
    ) -> Result<bool, WitnessGap> {
        let Some((index, value)) = self.literal(predicate, value) else {
            return Ok(false);
        };
        if let Some(held) = wanted.get(&index) {
            return Ok(*held == value);
        }
        let group = self.reads[index];
        wanted.insert(index, !value);
        let other = self.meets(group, wanted);
        wanted.insert(index, value);
        let this = self.meets(group, wanted);
        wanted.remove(&index);
        Ok(!other? && this?)
    }

    /// One pass of [`Self::settle`] over `pending`, without looking ahead.
    fn settle_once(
        &mut self,
        pending: &mut Vec<(&'a Predicate, bool)>,
        wanted: &mut BTreeMap<usize, bool>,
        assigned: &mut Vec<usize>,
    ) -> Result<bool, WitnessGap> {
        let mut at = 0;
        while at < pending.len() {
            let (predicate, value) = pending[at];
            match predicate {
                Predicate::All(children) | Predicate::Any(children)
                    if matches!(predicate, Predicate::All(_)) == value =>
                {
                    pending.splice(at..=at, children.iter().map(|child| (child, value)));
                }
                Predicate::All(_) | Predicate::Any(_) => at += 1,
                Predicate::Not(inner) => pending[at] = (inner, !value),
                atom => {
                    pending.remove(at);
                    let Some(index) = self.atoms.iter().position(|known| *known == atom) else {
                        return Ok(false);
                    };
                    match wanted.get(&index) {
                        Some(held) if *held != value => return Ok(false),
                        Some(_) => {}
                        None => {
                            wanted.insert(index, value);
                            assigned.push(index);
                            if !self.meets(self.reads[index], wanted)? {
                                return Ok(false);
                            }
                        }
                    }
                }
            }
        }
        Ok(true)
    }

    /// Each group searched, base first, for the first combination that decides its atoms as
    /// `wanted` says; `None` when some group has none.
    fn check(&mut self, wanted: &BTreeMap<usize, bool>) -> Result<Option<Overrides>, WitnessGap> {
        let mut overrides = Overrides::new();
        let mut groups: BTreeSet<Option<usize>> = BTreeSet::new();
        for at in wanted.keys() {
            groups.insert(self.reads[*at]);
        }
        for group in groups {
            let Some(combination) = self.first_meeting(group, wanted)? else {
                return Ok(None);
            };
            if let Some(group) = group {
                overrides.extend(self.combination(group, combination));
            }
        }
        Ok(Some(overrides))
    }

    /// The first combination of `group`, base first, that decides its atoms as `wanted` says.
    fn first_meeting(
        &mut self,
        group: Option<usize>,
        wanted: &BTreeMap<usize, bool>,
    ) -> Result<Option<usize>, WitnessGap> {
        let combinations = group.map_or(1, |group| {
            product(&self.groups[group])
                .min(MAX_CANDIDATES.saturating_mul(MAX_ENUMERATED_PER_CANDIDATE))
        });
        for combination in 0..combinations {
            let truths = self.truths(group, combination)?;
            if wanted
                .iter()
                .filter(|(at, _)| self.reads[**at] == group)
                .all(|(at, value)| truths[*at] == Some(*value))
            {
                return Ok(Some(combination));
            }
        }
        Ok(None)
    }

    /// Whether some combination of `group` decides its atoms as `wanted` says: [`Self::check`]
    /// for that group alone, remembered.
    fn meets(
        &mut self,
        group: Option<usize>,
        wanted: &BTreeMap<usize, bool>,
    ) -> Result<bool, WitnessGap> {
        let key: Truths = wanted
            .iter()
            .filter(|(at, _)| self.reads[**at] == group)
            .map(|(at, value)| (*at, *value))
            .collect();
        if let Some(known) = self.feasible.get(&(group, key.clone())) {
            return Ok(*known);
        }
        let met = self.first_meeting(group, wanted)?.is_some();
        self.feasible.insert((group, key), met);
        Ok(met)
    }

    /// The overrides at `combination` of `group`, first path fastest, `0` the base.
    fn combination(&self, group: usize, combination: usize) -> Overrides {
        let mut overrides = Overrides::new();
        let mut remaining = combination;
        for (path, alternatives) in &self.groups[group] {
            let radix = alternatives.len() + 1;
            let chosen = remaining % radix;
            remaining /= radix;
            if chosen > 0 {
                overrides.insert(path.clone(), alternatives[chosen - 1].clone());
            }
        }
        overrides
    }

    /// How the atoms decide at `combination` of `group`, everything else at its base: every atom
    /// at the base, and the group's own atoms elsewhere, the others left undecided.
    ///
    /// The base is built once, and any other combination differs from it only in the top-level
    /// fields its overrides lie in: those alone are built ([`Builder::fields`]), or not built at
    /// all where the overrides only set leaves, or leave out or null optional members, the base
    /// holds ([`rebuilt_fields`]), and only they are bound again ([`crate::input::rebind`]). A
    /// base the input's types refuse has every combination built and bound whole.
    fn truths(
        &mut self,
        group: Option<usize>,
        combination: usize,
    ) -> Result<Vec<Option<bool>>, WitnessGap> {
        let key = if combination == 0 {
            (usize::MAX, 0)
        } else {
            (group.unwrap_or(usize::MAX), combination)
        };
        if let Some(known) = self.truths.get(&key) {
            return Ok(known.clone());
        }
        if self.base.is_none() {
            let input = self.builder.input(self.command, &Overrides::new())?;
            let facts = crate::flatten(self.builder.ir, self.command, &input).ok();
            self.base = Some((input, facts));
        }
        let decided = |at: usize| combination == 0 || self.reads[at] == group;
        let truth = |atom: &Predicate, facts: &dyn ess_primitives::facts::FactSource| match atom
            .evaluate(facts)
        {
            Truth::True => Some(true),
            Truth::False => Some(false),
            Truth::Unknown => None,
        };
        let undecided = vec![None; self.atoms.len()];
        let overrides =
            group.map_or_else(Overrides::new, |group| self.combination(group, combination));
        let rebound = match &self.base {
            Some((_, None)) if combination == 0 => Some(undecided.clone()),
            Some((_, Some(facts))) if combination == 0 => {
                Some(self.atoms.iter().map(|atom| truth(atom, facts)).collect())
            }
            Some((input, Some(facts))) => {
                let changed = match rebuilt_fields(self.builder.ir, self.command, input, &overrides)
                {
                    Some(changed) => changed,
                    None => self.builder.fields(self.command, &overrides)?,
                };
                Some(match crate::input::rebind(facts, &changed, &self.types) {
                    Ok(rebound) => self
                        .atoms
                        .iter()
                        .enumerate()
                        .map(|(at, atom)| {
                            if decided(at) {
                                truth(atom, &rebound)
                            } else {
                                None
                            }
                        })
                        .collect(),
                    Err(_) => undecided.clone(),
                })
            }
            _ => None,
        };
        let truths = if let Some(truths) = rebound {
            truths
        } else {
            let input = self.builder.input(self.command, &overrides)?;
            match crate::flatten(self.builder.ir, self.command, &input) {
                Ok(facts) => self
                    .atoms
                    .iter()
                    .enumerate()
                    .map(|(at, atom)| {
                        if decided(at) {
                            truth(atom, &facts)
                        } else {
                            None
                        }
                    })
                    .collect(),
                Err(_) => undecided,
            }
        };
        self.truths.insert(key, truths.clone());
        Ok(truths)
    }
}

/// The top-level input fields `overrides` changes in `base`, each with its new value (`None`: left
/// out), where [`Builder::input`] would build exactly `base` with those values in place: every
/// override sets a leaf (a primitive or an enum) `base` holds, or leaves out or nulls an
/// `Optional` member, at a path that reaches it through struct members `base` holds. `None` for
/// any other override, a list's or a union's inside included, which is built instead.
fn rebuilt_fields(
    ir: &EssIr,
    command: &ResolvedCommand,
    base: &BTreeMap<String, Node>,
    overrides: &Overrides,
) -> Option<BTreeMap<String, Option<Node>>> {
    let mut changed: BTreeMap<String, Option<Node>> = BTreeMap::new();
    for (path, choice) in overrides {
        let (first, rest) = path.segments().split_first()?;
        let field = command.input.iter().find(|field| &field.name == first)?;
        let slot = changed
            .entry(field.name.clone())
            .or_insert_with(|| base.get(&field.name).cloned());
        set_in_place(ir, &field.type_ref, slot, rest, choice, 0)?;
    }
    Some(changed)
}

/// [`rebuilt_fields`] for one override: `choice` put at `rest` below the member of type
/// `type_ref` that holds `slot`, or `None` where the builder would build something else there.
fn set_in_place(
    ir: &EssIr,
    type_ref: &ResolvedTypeRef,
    slot: &mut Option<Node>,
    rest: &[String],
    choice: &Choice,
    depth: usize,
) -> Option<()> {
    if depth > MAX_TYPE_DEPTH {
        return None;
    }
    let Some((segment, deeper)) = rest.split_first() else {
        match choice {
            Choice::Omit if type_ref.is_optional() => *slot = None,
            Choice::Null if type_ref.is_optional() => *slot = Some(Node::Null),
            Choice::Value(value) if slot.is_some() && holds_leaf(ir, type_ref, depth) => {
                *slot = Some(value.clone());
            }
            _ => return None,
        }
        return Some(());
    };
    let fields = struct_fields(ir, type_ref, depth)?;
    let member = fields.iter().find(|field| &field.name == segment)?;
    let Some(Node::Map(members)) = slot else {
        return None;
    };
    let mut inner = Some(members.get(segment)?.clone());
    set_in_place(ir, &member.type_ref, &mut inner, deeper, choice, depth + 1)?;
    match inner {
        Some(node) => members.insert(segment.clone(), node),
        None => members.remove(segment),
    };
    Some(())
}

/// Whether a value of `type_ref` is a leaf a [`Choice::Value`] replaces as given: a primitive or
/// an enum, through any `Optional` or newtype.
fn holds_leaf(ir: &EssIr, type_ref: &ResolvedTypeRef, depth: usize) -> bool {
    if depth > MAX_TYPE_DEPTH {
        return false;
    }
    match type_ref {
        ResolvedTypeRef::Optional { of } => holds_leaf(ir, of, depth + 1),
        ResolvedTypeRef::Primitive { .. } => true,
        ResolvedTypeRef::Declared { name } => match &ir.named_type(name).body {
            ResolvedBody::Newtype { of, .. } => holds_leaf(ir, of, depth + 1),
            ResolvedBody::Enum { .. } => true,
            _ => false,
        },
        _ => false,
    }
}

/// The members of the struct a value of `type_ref` is, through any `Optional` or newtype.
fn struct_fields<'x>(
    ir: &'x EssIr,
    type_ref: &'x ResolvedTypeRef,
    depth: usize,
) -> Option<&'x [ess_compiler::ir::ResolvedField]> {
    if depth > MAX_TYPE_DEPTH {
        return None;
    }
    match type_ref {
        ResolvedTypeRef::Optional { of } => struct_fields(ir, of, depth + 1),
        ResolvedTypeRef::Declared { name } => match &ir.named_type(name).body {
            ResolvedBody::Newtype { of, .. } => struct_fields(ir, of, depth + 1),
            ResolvedBody::Struct { fields, .. } => Some(fields),
            _ => None,
        },
        _ => None,
    }
}

thread_local! {
    /// The steps [`Directed`] has taken on this thread ([`directed_steps`]).
    static STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

thread_local! {
    /// The whole inputs built on this thread ([`inputs_built`]).
    static BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

thread_local! {
    /// The copies of a whole input builder the witness search made on this thread
    /// ([`builders_cloned`]).
    static CLONED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// `run`'s result, and how many copies of a whole input builder the witness search made on this
/// thread while it ran: every map and set it records, keyed by fact path, copied at once.
///
/// A count rather than a clock, so a test can hold the search to a work bound that a loaded host
/// cannot trip.
pub fn builders_cloned<T>(run: impl FnOnce() -> T) -> (T, usize) {
    let before = CLONED.with(std::cell::Cell::get);
    let out = run();
    let after = CLONED.with(std::cell::Cell::get);
    (out, after.saturating_sub(before))
}

/// The count of [`CLONED`] on this thread.
pub(crate) fn taken_cloned() -> usize {
    CLONED.with(std::cell::Cell::get)
}

/// Adds `more` to the count of [`CLONED`] on this thread.
pub(crate) fn add_cloned(more: usize) {
    CLONED.with(|it| it.set(it.get() + more));
}

/// `run`'s result, and how many whole command inputs the witness search built on this thread
/// while it ran, each candidate and each half of a candidate's pair counted once.
///
/// A count rather than a clock, so a test can hold the search to a work bound that a loaded host
/// cannot trip.
pub fn inputs_built<T>(run: impl FnOnce() -> T) -> (T, usize) {
    let before = BUILT.with(std::cell::Cell::get);
    let out = run();
    let after = BUILT.with(std::cell::Cell::get);
    (out, after.saturating_sub(before))
}

/// The count of [`BUILT`] on this thread.
pub(crate) fn taken_built() -> usize {
    BUILT.with(std::cell::Cell::get)
}

/// Adds `more` to the count of [`BUILT`] on this thread.
pub(crate) fn add_built(more: usize) {
    BUILT.with(|it| it.set(it.get() + more));
}

/// The scope [`under_test`] holds on this thread as far as a search reads it, as the key of what a
/// search inside it made: empty where none is open or the branch copies no `Optional` input path,
/// as [`copied_under_test`] then answers nothing for every command.
///
/// [`copied_under_test`] is the only read of the scope, and it answers from the command named and
/// the paths copied alone, so two scopes with the same key answer every search alike. Every scenario
/// opens a scope for its own branch, and most branches copy no `Optional` input: with the whole
/// scope in the key, a row every scenario creates first was created afresh for each of them. On a
/// downstream specification of 782 scenarios 187,725 rows were created, of 51,091 distinct
/// creations, and 25,968 differed from an earlier one in the scope alone.
pub(crate) fn under_test_read_key() -> String {
    UNDER_TEST.with(|scope| match scope.borrow().as_ref() {
        Some((name, copied)) if !copied.is_empty() => format!("{name}:{copied:?}"),
        _ => String::new(),
    })
}

/// [`under_test_read_key`] as a computation that searches inputs only for the commands in
/// `commands` reads it: empty where the branch under test is of another command, since
/// [`copied_under_test`] then answers nothing for every command it asks about.
pub(crate) fn under_test_read_key_within(
    commands: &BTreeSet<ess_domain::name::QualifiedName>,
) -> String {
    UNDER_TEST.with(|scope| match scope.borrow().as_ref() {
        Some((name, copied)) if !copied.is_empty() && commands.contains(name) => {
            format!("{name}:{copied:?}")
        }
        _ => String::new(),
    })
}

/// `run`'s result, and how many steps the guard-directed search took on this thread while it ran:
/// one per truth value it broke a goal down to, pruned or not.
///
/// A count rather than a clock, so a test can hold synthesis to a work bound that a loaded host
/// cannot trip.
pub fn directed_steps<T>(run: impl FnOnce() -> T) -> (T, usize) {
    let before = STEPS.with(std::cell::Cell::get);
    let out = run();
    let after = STEPS.with(std::cell::Cell::get);
    (out, after.saturating_sub(before))
}

/// The count of [`STEPS`] on this thread.
pub(crate) fn taken_steps() -> usize {
    STEPS.with(std::cell::Cell::get)
}

/// Adds `more` to the count of [`STEPS`] on this thread.
pub(crate) fn add_steps(more: usize) {
    STEPS.with(|it| it.set(it.get() + more));
}

/// The atoms of a guard: everything under its connectives.
fn guard_atoms(predicate: &Predicate) -> Vec<&Predicate> {
    match predicate {
        Predicate::All(children) | Predicate::Any(children) => {
            children.iter().flat_map(guard_atoms).collect()
        }
        Predicate::Not(inner) => guard_atoms(inner),
        atom => vec![atom],
    }
}

/// The children of every connective of two or more children in a guard, outermost first.
fn connectives(predicate: &Predicate) -> Vec<&[Predicate]> {
    match predicate {
        Predicate::All(children) | Predicate::Any(children) => {
            let mut found = Vec::new();
            if children.len() >= 2 {
                found.push(children.as_slice());
            }
            found.extend(children.iter().flat_map(connectives));
            found
        }
        Predicate::Not(inner) => connectives(inner),
        _ => Vec::new(),
    }
}

/// How many positions of the enumeration are walked, per candidate the bound allows, before
/// synthesis stops looking for distinct ones. Repeats are skipped, so without this a ladder whose
/// alternatives are all repeats would be walked to its full product.
const MAX_ENUMERATED_PER_CANDIDATE: usize = 16;

/// What a candidate puts at one fact path in place of the base witness.
#[derive(Debug, Clone, PartialEq)]
enum Choice {
    /// This value.
    Value(Node),
    /// Nothing: the `Optional` member at this path is left out of the input — absent from its
    /// mapping, never present as `null`.
    Omit,
    /// The `Optional` member at this path sent as an explicit `null`: its absence spelled the way the
    /// `null_when_absent` field it is copied into spells it (beyond10x/ess#139), so the value a
    /// suite expects there is the one a correct implementation publishes.
    Null,
    /// A list of this many elements: element 0 built at `<path>.0` from the declared element type
    /// like any other value and varied there by the same ladders, and every further element a
    /// copy of it. A list a quantifier walks is also tried widened afterwards
    /// (`quantified_first`), so a quantifier is not decided by element 0 alone.
    Elements(usize),
    /// A list a `distinct` reads (ess/22): element 0 as [`Self::Elements`] builds it, and each further
    /// element built at its own position and a further [`Distinction`], so its key differs; with a
    /// [`Repeat`], the last element then carries element 0's key again.
    Keyed(Keyed),
}

/// The shape of a list a `distinct` reads (`docs/design/expression-family-source22.md`,
/// `distinct`): how many elements, and whether the last repeats the first one's key.
#[derive(Debug, Clone, PartialEq)]
struct Keyed {
    /// How many elements the list holds.
    held: usize,
    /// Where the last element repeats element 0's key; `None` keeps every key apart.
    repeat: Option<Repeat>,
}

/// The key a duplicate repeats: the members under the element that hold it (none for the element
/// itself), and whether it is an instant, which is repeated in another spelling.
#[derive(Debug, Clone, PartialEq)]
struct Repeat {
    member: Vec<String>,
    instant: bool,
}

/// Filter only after building all bounded alternatives: an invalid base does not rule out later
/// values. The caller counts exactly these admitted candidates when deciding outcome guards.
///
/// An `Optional` field a candidate leaves out is admitted as the absence it is.
fn admitted_inputs(
    ir: &EssIr,
    command: &ResolvedCommand,
    mut inputs: Vec<BTreeMap<String, Node>>,
) -> Vec<BTreeMap<String, Node>> {
    inputs.retain(|input| {
        command
            .input
            .iter()
            .all(|field| match input.get(&field.name) {
                Some(value) => {
                    crate::input::validate_typed_value(ir, &field.type_ref, value).is_ok()
                }
                None => field.type_ref.is_optional(),
            })
    });
    inputs
}

/// How many candidates the ladders describe, capped at [`MAX_CANDIDATES`].
///
/// Each ladder has one more position than it has alternatives, because position zero is "leave the
/// base value alone". The product is saturating: a command with many varied fields is bounded, not
/// overflowed. Only a count now: the candidates enumerated skip repeats, so the list is at most
/// this long.
#[cfg(test)]
fn combinations<T>(ladders: &[(FactPath, Vec<T>)]) -> usize {
    product(ladders).min(MAX_CANDIDATES)
}

/// How many candidates the ladders describe, uncapped and saturating.
fn product<T>(ladders: &[(FactPath, Vec<T>)]) -> usize {
    ladders.iter().fold(1usize, |total, (_, alternatives)| {
        total.saturating_mul(alternatives.len() + 1)
    })
}

/// Every fact path the guards read, in path order.
fn read_paths(guards: &[&Predicate]) -> BTreeSet<FactPath> {
    guards
        .iter()
        .flat_map(|guard| guard.fact_paths())
        .cloned()
        .collect()
}

/// Every path a list could sit at for the guards to read into it: each proper prefix of a path
/// they read, and each collection a quantifier walks.
///
/// Over-approximate on purpose. Only a prefix that lands on a declared `List` is expanded, so a
/// prefix that names a struct costs nothing — and a list no guard reads is never expanded at all,
/// which keeps a type that refers to itself through a list as finite as it was.
fn list_reads(guards: &[&Predicate]) -> BTreeSet<FactPath> {
    let mut found = BTreeSet::new();
    for path in read_paths(guards) {
        let segments = path.segments();
        for end in 1..segments.len() {
            found.insert(FactPath::from_segments(&segments[..end]));
        }
    }
    for guard in guards {
        for over in guard.quantified_collections() {
            found.insert(over.clone());
        }
    }
    found
}

/// How many elements a list must hold for the guards' reads of it by position to land: one more
/// than the greatest ordinal read under it. `tags.0 == vip` needs one; `lines.2.quantity` three.
///
/// Keyed by every prefix followed by a numeric segment; only a prefix that is a declared `List`
/// is ever looked up.
fn positional_reads(guards: &[&Predicate]) -> BTreeMap<FactPath, usize> {
    let mut found: BTreeMap<FactPath, usize> = BTreeMap::new();
    for path in read_paths(guards) {
        let segments = path.segments();
        for end in 1..segments.len() {
            if let Ok(ordinal) = segments[end].parse::<usize>() {
                let needed = found
                    .entry(FactPath::from_segments(&segments[..end]))
                    .or_default();
                *needed = (*needed).max(ordinal.saturating_add(1));
            }
        }
    }
    found
}

/// The `Optional` members the guards test for presence, one per `defined(x)`.
///
/// `x` itself where it is an optional member, and otherwise the deepest optional member it reaches
/// through: leaving out `address` is the only way `defined(address.line2)` can be false when
/// `line2` is required.
fn omissions(guards: &[&Predicate], optionals: &BTreeSet<FactPath>) -> Vec<FactPath> {
    fn walk(predicate: &Predicate, found: &mut Vec<FactPath>) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, found);
                }
            }
            Predicate::Not(inner) => walk(inner, found),
            Predicate::Defined(path) => found.push(path.clone()),
            _ => {}
        }
    }
    let mut read = Vec::new();
    for guard in guards {
        walk(guard, &mut read);
    }
    let mut omitted = BTreeSet::new();
    for path in read {
        let segments = path.segments();
        if let Some(member) = (1..=segments.len())
            .rev()
            .map(|end| FactPath::from_segments(&segments[..end]))
            .find(|prefix| optionals.contains(prefix))
        {
            omitted.insert(member);
        }
    }
    omitted.into_iter().collect()
}

/// The lists two or more `exists` quantifiers of `guards` walk, each comparing its element with a
/// text literal by `==` (`exists p in permissions: p == telephony`), with those literals, distinct,
/// in the order the guards write them (beyond10x/ess#761), under `not` as well as beside it.
fn member_literals(guards: &[&Predicate]) -> Vec<(FactPath, Vec<Node>)> {
    fn walk(predicate: &Predicate, found: &mut BTreeMap<FactPath, Vec<Node>>) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, found);
                }
            }
            Predicate::Not(inner) => walk(inner, found),
            Predicate::Exists(quantified) => {
                let Some(over) = quantified.over.fact() else {
                    return;
                };
                let Predicate::Compare {
                    left,
                    op: CompareOp::Eq,
                    right,
                    ..
                } = &quantified.body
                else {
                    return;
                };
                let binder = |operand: &Operand| {
                    matches!(operand, Operand::Fact(path)
                        if path.segments().len() == 1 && path.namespace() == quantified.bind)
                };
                for (element, other) in [(left, right), (right, left)] {
                    if let (true, Operand::Literal(FactValue::Text(literal))) =
                        (binder(element), other)
                    {
                        let members = found.entry(over.clone()).or_default();
                        let node = Node::Text(literal.clone());
                        if !members.contains(&node) {
                            members.push(node);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let mut found = BTreeMap::new();
    for guard in guards {
        walk(guard, &mut found);
    }
    found
        .into_iter()
        .filter(|(_, members)| members.len() > 1)
        .collect()
}

/// Every quantifier body under `predicate`, rebound onto the first element of what it walks.
///
/// Nested quantifiers are rebound in turn, so `exists o in orders: exists l in o.lines: …` reaches
/// `orders.0.lines.0`. A binder a nested quantifier shadows is left to that quantifier.
fn element_bodies(predicate: &Predicate, found: &mut Vec<Predicate>) {
    match predicate {
        Predicate::All(children) | Predicate::Any(children) => {
            for child in children {
                element_bodies(child, found);
            }
        }
        Predicate::Not(inner) => element_bodies(inner, found),
        // A test over another entity's rows (ess/27) has no element the input could hold, and
        // an input guard never admits one.
        Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
            if let Some(over) = quantified.over.fact() {
                let body = rebind(&quantified.body, &quantified.bind, &over.child("0"));
                element_bodies(&body, found);
                found.push(body);
            }
        }
        _ => {}
    }
}

/// `predicate` with every read rooted at `bind` moved under `prefix`.
fn rebind(predicate: &Predicate, bind: &str, prefix: &FactPath) -> Predicate {
    remapped(
        predicate,
        &|path: &FactPath| {
            (path.namespace() == bind).then(|| {
                let mut moved = prefix.clone();
                for segment in &path.segments()[1..] {
                    moved = moved.child(segment);
                }
                moved
            })
        },
        &[],
    )
}

/// `predicate` with every read `map` answers moved to the path it answers, and every other read
/// kept. A read rooted at a quantifier's binder is the quantifier's own, so it is never offered to
/// `map`: `bound` holds the binders in scope.
fn remapped(
    predicate: &Predicate,
    map: &dyn Fn(&FactPath) -> Option<FactPath>,
    bound: &[&str],
) -> Predicate {
    let path = |read: &FactPath| {
        if bound.contains(&read.namespace()) {
            read.clone()
        } else {
            map(read).unwrap_or_else(|| read.clone())
        }
    };
    let operand = |operand: &Operand| operand.map_path(path);
    match predicate {
        Predicate::Always => Predicate::Always,
        Predicate::Never => Predicate::Never,
        Predicate::All(children) => Predicate::All(
            children
                .iter()
                .map(|child| remapped(child, map, bound))
                .collect(),
        ),
        Predicate::Any(children) => Predicate::Any(
            children
                .iter()
                .map(|child| remapped(child, map, bound))
                .collect(),
        ),
        Predicate::Not(inner) => Predicate::Not(Box::new(remapped(inner, map, bound))),
        Predicate::Trimmed(inner) => Predicate::Trimmed(Box::new(remapped(inner, map, bound))),
        Predicate::Compare {
            left,
            op,
            right,
            kind,
        } => Predicate::Compare {
            kind: *kind,
            left: operand(left),
            op: *op,
            right: operand(right),
        },
        Predicate::Truthy(read) => Predicate::Truthy(path(read)),
        Predicate::Defined(read) => Predicate::Defined(path(read)),
        Predicate::AnyOf { path: read, values } => Predicate::AnyOf {
            path: path(read),
            values: values.clone(),
        },
        Predicate::NoneOf { path: read, values } => Predicate::NoneOf {
            path: path(read),
            values: values.clone(),
        },
        Predicate::TextMatch {
            path: read,
            op,
            value,
        } => Predicate::TextMatch {
            path: path(read),
            op: *op,
            value: value.clone(),
        },
        Predicate::FoldMatch {
            path: read,
            op,
            values,
        } => Predicate::FoldMatch {
            path: path(read),
            op: *op,
            values: values.clone(),
        },
        Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
            let mut inside = bound.to_vec();
            inside.push(&quantified.bind);
            let inner = ess_primitives::predicate::Quantified {
                over: quantified.over.map_fact(|over| path(over)),
                bind: quantified.bind.clone(),
                body: remapped(&quantified.body, map, &inside),
            };
            if matches!(predicate, Predicate::Forall(_)) {
                Predicate::Forall(Box::new(inner))
            } else {
                Predicate::Exists(Box::new(inner))
            }
        }
        Predicate::Distinct(distinct) => {
            Predicate::Distinct(Box::new(ess_primitives::predicate::Distinct {
                over: path(&distinct.over),
                ..(**distinct).clone()
            }))
        }
        Predicate::Window(window) => Predicate::Window(Box::new(window.map_path(path))),
    }
}

/// Every literal the guards compare `path` against, in the order they write them.
fn literals_at(guards: &[&Predicate], path: &FactPath) -> Vec<FactValue> {
    let mut found = Vec::new();
    for guard in guards {
        collect_literals(guard, path, &mut found);
    }
    found
}

/// Whether any guard orders `path` with `<`, `<=`, `>` or `>=`, against a literal or another fact.
fn ordered_at(guards: &[&Predicate], path: &FactPath) -> bool {
    fn walk(predicate: &Predicate, path: &FactPath) -> bool {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                children.iter().any(|child| walk(child, path))
            }
            Predicate::Not(inner) => walk(inner, path),
            Predicate::Compare {
                left, op, right, ..
            } => {
                op.needs_ordering()
                    && [left, right]
                        .into_iter()
                        .any(|operand| reads_at(operand, path))
            }
            Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
                walk(&quantified.body, path)
            }
            _ => false,
        }
    }
    guards.iter().any(|guard| walk(guard, path))
}

/// Whether `operand` reads the fact at `path` as it is where present: the fact itself, or
/// `coalesce(<path>, <literal>)` (beyond10x/ess#620), whose literals and orderings are the
/// fact's own wherever it is present.
fn reads_at(operand: &Operand, path: &FactPath) -> bool {
    match operand {
        Operand::Fact(read) => read == path,
        Operand::Derived(derived) => derived.coalesced().is_some_and(|(read, _)| read == path),
        Operand::Literal(_) | Operand::Offset(_) => false,
    }
}

/// The `Optional` members a guard reads only through `coalesce(…)` (beyond10x/ess#620), each by
/// the outermost optional prefix of what it reads, as [`omissions`] names them. Absent, such a
/// member decides the guard as the call's other argument does, so the absent input is a witness
/// like any other; a member any comparison also reads directly is left out, because there its
/// absence is `Unknown`.
fn coalesced_absences(guards: &[&Predicate], optionals: &BTreeSet<FactPath>) -> Vec<FactPath> {
    fn walk(predicate: &Predicate, coalesced: &mut Vec<FactPath>, direct: &mut Vec<FactPath>) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, coalesced, direct);
                }
            }
            Predicate::Not(inner) => walk(inner, coalesced, direct),
            Predicate::Defined(_) => {}
            Predicate::Compare { left, right, .. } => {
                for operand in [left, right] {
                    match operand {
                        Operand::Derived(derived) if derived.reads_absence() => {
                            coalesced.push(derived.parent().clone());
                        }
                        other => direct.extend(other.fact_path().cloned()),
                    }
                }
            }
            other => direct.extend(other.fact_paths().into_iter().cloned()),
        }
    }
    let (mut coalesced, mut direct) = (Vec::new(), Vec::new());
    for guard in guards {
        walk(guard, &mut coalesced, &mut direct);
    }
    let member = |path: &FactPath| {
        let segments = path.segments();
        (1..=segments.len())
            .rev()
            .map(|end| FactPath::from_segments(&segments[..end]))
            .find(|prefix| optionals.contains(prefix))
    };
    let direct: BTreeSet<FactPath> = direct.iter().filter_map(member).collect();
    let found: BTreeSet<FactPath> = coalesced
        .iter()
        .filter_map(member)
        .filter(|path| !direct.contains(path))
        .collect();
    found.into_iter().collect()
}

/// The walk behind [`literals_at`].
fn collect_literals(predicate: &Predicate, path: &FactPath, found: &mut Vec<FactValue>) {
    match predicate {
        Predicate::All(children) | Predicate::Any(children) => {
            for child in children {
                collect_literals(child, path, found);
            }
        }
        Predicate::Not(inner) => collect_literals(inner, path, found),
        Predicate::Compare {
            left, op: _, right, ..
        } => {
            for (operand, other) in [(left, right), (right, left)] {
                if reads_at(operand, path) {
                    if let Operand::Literal(value) = other {
                        found.push(value.clone());
                    }
                }
            }
        }
        Predicate::AnyOf { path: read, values } | Predicate::NoneOf { path: read, values } => {
            if read == path {
                found.extend(values.iter().cloned());
            }
        }
        // Walked, not skipped: a body may compare a free path against a literal beside the
        // element ones. A binder-rooted read cannot collide with `path`, which is a model path, so
        // no filtering is needed here — the equality test does it.
        Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
            collect_literals(&quantified.body, path, found);
        }
        // `L` itself satisfies its own operator, so it is tried as any text literal is.
        Predicate::TextMatch {
            path: read, value, ..
        } => {
            if let (true, Some(literal)) = (read == path, value.as_literal()) {
                found.push(literal.clone());
            }
        }
        // A literal with its ASCII case changed satisfies its own operator as the literal does, and
        // only an implementation that folds case accepts it: tried in the literal's place, it is the
        // witness a byte-wise comparison fails (beyond10x/ess#140). A literal with no ASCII letter
        // is its own case change.
        Predicate::FoldMatch {
            path: read, values, ..
        } => {
            if read == path {
                found.extend(values.iter().map(|value| match value {
                    FactValue::Text(text) => FactValue::Text(swap_ascii_case(text)),
                    other => other.clone(),
                }));
            }
        }
        // A literal padded with ASCII whitespace satisfies a `trimmed` operator as the literal does,
        // and only an implementation that trims accepts it: tried in the literal's place
        // (beyond10x/ess#532). Under a fold the literal is already in its other ASCII case.
        Predicate::Trimmed(inner) => {
            let mut wrapped = Vec::new();
            collect_literals(inner, path, &mut wrapped);
            found.extend(wrapped.into_iter().map(|value| match value {
                FactValue::Text(text) => FactValue::Text(trim_padded(&text)),
                other => other,
            }));
        }
        // A calendar window over `path` decides at the boundaries of its days and hours: every
        // instant a second either side of each, on the reference week, spelled in UTC — so a
        // window at a non-zero offset is always sent an instant written with another offset than
        // its own (`docs/design/calendar-window-guards.md`).
        Predicate::Window(window) => {
            if window.at.fact_path() == Some(path) {
                found.extend(
                    window
                        .boundaries()
                        .into_iter()
                        .map(|instant| FactValue::Text(instant.to_rfc3339())),
                );
            }
        }
        Predicate::Always
        | Predicate::Never
        | Predicate::Truthy(_)
        | Predicate::Defined(_)
        | Predicate::Distinct(_) => {}
    }
}

/// The longest list a `distinct` is shaped to ([`Choice::Keyed`]): a `.count` compared with a
/// larger literal keeps the count ladder's own lengths.
const MAX_KEYED: usize = 16;

/// One list a `distinct` among the guards reads ([`keyed_lists`]).
struct KeyedList {
    /// Where it sits in the input: `files`, or `groups.0.members` under a quantifier rebound onto
    /// its first element.
    path: FactPath,
    /// The key a duplicate repeats.
    repeat: Repeat,
    /// The lengths a guard's `.count` of the list is compared at, from two to [`MAX_KEYED`].
    required: Vec<usize>,
}

/// The candidates for `guards` with the ones that decide each `distinct` among them first
/// (`docs/design/expression-family-source22.md`, `distinct`).
///
/// A `distinct` guard's two sides are witnessed by lists that decide it rather than by a list of
/// none or one, which holds vacuously and passes a target that compares nothing: for each list,
/// a duplicate that is neither adjacent nor whole — the third element repeats the first one's key,
/// in another spelling where it is an instant — beside every other such list held distinct, and a
/// duplicate at each length a guard's `.count` of the list requires; then every list distinct with
/// two elements; then each list distinct at each such length. A list under a quantifier is shaped
/// in the first element of each enclosing list, which then holds one. Tried first, so the refusing
/// branch is sent the duplicate and the accepting branch the distinct lists. Only commands with
/// such a guard get them, so every other suite keeps its bytes.
fn decisive_first(
    builder: &mut Builder<'_>,
    command: &ResolvedCommand,
    guards: &[&Predicate],
    mut inputs: Vec<BTreeMap<String, Node>>,
) -> Result<Vec<BTreeMap<String, Node>>, WitnessGap> {
    let keyed = keyed_lists(builder, guards);
    if keyed.is_empty() {
        return Ok(inputs);
    }
    let shaped = |held: usize, repeat: Option<&Repeat>| {
        Choice::Keyed(Keyed {
            held,
            repeat: repeat.cloned(),
        })
    };
    let mut spread: BTreeMap<FactPath, Choice> = BTreeMap::new();
    for list in &keyed {
        for enclosing in enclosing_lists(builder, &list.path) {
            spread.entry(enclosing).or_insert(Choice::Elements(1));
        }
        spread.insert(list.path.clone(), shaped(2, None));
    }
    let mut choices: Vec<BTreeMap<FactPath, Choice>> = Vec::new();
    for list in &keyed {
        for held in
            std::iter::once(3).chain(list.required.iter().copied().filter(|held| *held != 3))
        {
            let mut overrides = spread.clone();
            overrides.insert(list.path.clone(), shaped(held, Some(&list.repeat)));
            choices.push(overrides);
        }
    }
    choices.push(spread.clone());
    for list in &keyed {
        for &held in list.required.iter().filter(|held| **held != 2) {
            let mut overrides = spread.clone();
            overrides.insert(list.path.clone(), shaped(held, None));
            choices.push(overrides);
        }
    }
    let mut decisive = Vec::new();
    for overrides in &choices {
        let input = builder.input(command, overrides)?;
        if !decisive.contains(&input) {
            decisive.push(input);
        }
    }
    inputs.retain(|input| !decisive.contains(input));
    decisive.extend(inputs);
    inputs = decisive;
    inputs.truncate(MAX_CANDIDATES);
    Ok(inputs)
}

/// The lists enclosing `path` at their first element — `groups` for `groups.0.members` — that the
/// builder varies: each must hold an element for the list inside it to exist.
fn enclosing_lists(builder: &Builder<'_>, path: &FactPath) -> Vec<FactPath> {
    let segments = path.segments();
    (1..segments.len())
        .filter(|&end| segments[end] == "0")
        .map(|end| FactPath::from_segments(&segments[..end]))
        .filter(|enclosing| builder.lists.contains(enclosing))
        .collect()
}

/// How many elements a list a quantifier walks is widened to.
const QUANTIFIED_ELEMENTS: usize = 3;

/// The most distinct element values of one list, taken from the candidates, tried as the elements
/// either side of the deciding one.
const MAX_FILLERS: usize = 8;

/// The lists of the input a quantifier of `guards` walks — and, through the quantifier bodies the
/// search rebinds onto their first element, a member of a bound element — that the builder varies
/// and no `distinct` shapes, deepest first so a list inside an element is widened before the
/// element is moved or copied; and each such quantifier, with the list it walks.
fn quantified_lists(
    builder: &Builder<'_>,
    guards: &[&Predicate],
) -> (Vec<FactPath>, Vec<(FactPath, Predicate)>) {
    fn walk(predicate: &Predicate, found: &mut Vec<(FactPath, Predicate)>) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, found);
                }
            }
            Predicate::Not(inner) => walk(inner, found),
            Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
                if let Some(over) = quantified.over.fact() {
                    found.push((over.clone(), predicate.clone()));
                }
                walk(&quantified.body, found);
            }
            _ => {}
        }
    }
    let mut leaves = Vec::new();
    for guard in guards {
        walk(guard, &mut leaves);
    }
    let keyed: Vec<FactPath> = keyed_lists(builder, guards)
        .into_iter()
        .map(|list| list.path)
        .collect();
    let walked = |path: &FactPath| {
        builder.lists.contains(path) && builder.elements.contains_key(path) && !keyed.contains(path)
    };
    leaves.retain(|(over, _)| walked(over));
    let mut lists: Vec<FactPath> = leaves.iter().map(|(over, _)| over.clone()).collect();
    lists.sort();
    lists.dedup();
    lists.sort_by_key(|list| std::cmp::Reverse(list.segments().len()));
    (lists, leaves)
}

/// The member of `node` that `segments` reach, a list by position and a struct by name.
fn descend_mut<'n>(node: &'n mut Node, segments: &[String]) -> Option<&'n mut Node> {
    segments.iter().try_fold(node, |at, segment| match at {
        Node::Map(fields) => fields.get_mut(segment),
        Node::Seq(items) => items.get_mut(segment.parse::<usize>().ok()?),
        _ => None,
    })
}

/// [`descend_mut`], to read.
fn descend<'n>(node: &'n Node, segments: &[String]) -> Option<&'n Node> {
    segments.iter().try_fold(node, |at, segment| match at {
        Node::Map(fields) => fields.get(segment),
        Node::Seq(items) => items.get(segment.parse::<usize>().ok()?),
        _ => None,
    })
}

/// The list at `list` in `input`, where it is one.
fn list_at<'n>(input: &'n BTreeMap<String, Node>, list: &FactPath) -> Option<&'n Vec<Node>> {
    let (root, rest) = list.segments().split_first()?;
    match descend(input.get(root)?, rest)? {
        Node::Seq(items) => Some(items),
        _ => None,
    }
}

/// [`list_at`], to write.
fn list_at_mut<'n>(
    input: &'n mut BTreeMap<String, Node>,
    list: &FactPath,
) -> Option<&'n mut Vec<Node>> {
    let (root, rest) = list.segments().split_first()?;
    match descend_mut(input.get_mut(root)?, rest)? {
        Node::Seq(items) => Some(items),
        _ => None,
    }
}

/// Whether `leaf` holds on `input`: `None` where it is not decided (a field `input` leaves out, a
/// read that misses).
fn holds(
    ir: &EssIr,
    command: &ResolvedCommand,
    input: &BTreeMap<String, Node>,
    leaf: &Predicate,
) -> Option<bool> {
    let facts = crate::input::flatten_partial(ir, command, input).ok()?;
    match facts.decide(leaf) {
        Decision::Satisfied => Some(true),
        Decision::Refuted(_) => Some(false),
        Decision::Unevaluable(_) => None,
    }
}

/// The bodies `body` becomes with one quantifier inside it, however deep, read as the other
/// quantifier.
fn nested_swaps(body: &Predicate) -> Vec<Predicate> {
    match body {
        Predicate::All(children) | Predicate::Any(children) => {
            let mut swaps = Vec::new();
            for (at, child) in children.iter().enumerate() {
                for swapped in nested_swaps(child) {
                    let mut all = children.clone();
                    all[at] = swapped;
                    swaps.push(if matches!(body, Predicate::All(_)) {
                        Predicate::All(all)
                    } else {
                        Predicate::Any(all)
                    });
                }
            }
            swaps
        }
        Predicate::Not(inner) => nested_swaps(inner)
            .into_iter()
            .map(|swapped| Predicate::Not(Box::new(swapped)))
            .collect(),
        Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
            let exists = matches!(body, Predicate::Exists(_));
            let make = |quantified| {
                if exists {
                    Predicate::Exists(quantified)
                } else {
                    Predicate::Forall(quantified)
                }
            };
            let mut swaps = vec![if exists {
                Predicate::Forall(quantified.clone())
            } else {
                Predicate::Exists(quantified.clone())
            }];
            for inner in nested_swaps(&quantified.body) {
                let mut deeper = quantified.clone();
                deeper.body = inner;
                swaps.push(make(deeper));
            }
            swaps
        }
        _ => Vec::new(),
    }
}

/// Whether the quantifier `leaf` over the list `over`, which one element decides on `input` (an
/// `exists` that holds, a `forall` that fails), is also decided apart from that element: read over
/// the list's first element alone, over its last alone, and as the other quantifier, it holds
/// otherwise — so a target reading only the first element, only the last, or `forall` for `exists`
/// answers `input` wrongly; and so, for a quantifier nested in the body ([`nested_swaps`]), a target
/// that reads it as the other quantifier where one element shows it can differ. `None` where the whole list decides the quantifier or it is undecided,
/// which asks nothing of the list's other elements.
fn decided_apart(
    ir: &EssIr,
    command: &ResolvedCommand,
    input: &BTreeMap<String, Node>,
    over: &FactPath,
    leaf: &Predicate,
) -> Option<bool> {
    let (Predicate::Forall(quantified) | Predicate::Exists(quantified)) = leaf else {
        return None;
    };
    let exists = matches!(leaf, Predicate::Exists(_));
    let held = holds(ir, command, input, leaf)?;
    if held != exists {
        return None;
    }
    let differs = |other: Option<bool>| other.is_some_and(|other| other != held);
    let other = if exists {
        Predicate::Forall(quantified.clone())
    } else {
        Predicate::Exists(quantified.clone())
    };
    // A quantifier nested in the body, read as the other quantifier, is held to the same where some
    // one element of `over` shows it can differ: where the leaf holds as it does on `input` and the
    // swapped one does not. An inner `forall` that holds is not told apart here: that needs a sibling
    // element with a mixed inner list in the refusing scenario
    // (story:a-nested-collection-quantifier-is-witnessed-apart).
    let nested_apart = nested_swaps(&quantified.body).into_iter().all(|body| {
        let mut swapped = quantified.clone();
        swapped.body = body;
        let swapped = if exists {
            Predicate::Exists(swapped)
        } else {
            Predicate::Forall(swapped)
        };
        let shown = list_at(input, over).is_some_and(|items| {
            items.iter().any(|item| {
                let mut cut = input.clone();
                if let Some(held_items) = list_at_mut(&mut cut, over) {
                    *held_items = vec![item.clone()];
                }
                holds(ir, command, &cut, leaf) == Some(held)
                    && differs(holds(ir, command, &cut, &swapped))
            })
        });
        !shown || differs(holds(ir, command, input, &swapped))
    });
    let alone = |last: bool| {
        let mut cut = input.clone();
        let items = list_at_mut(&mut cut, over)?;
        let kept = if last {
            items.last()?.clone()
        } else {
            items.first()?.clone()
        };
        *items = vec![kept];
        Some(cut)
    };
    Some(
        differs(holds(ir, command, input, &other))
            && nested_apart
            && [false, true]
                .into_iter()
                .all(|last| alone(last).is_some_and(|cut| differs(holds(ir, command, &cut, leaf)))),
    )
}

/// The quantifiers of `guard` over a list of `input` that one element decides and `input` does
/// not decide apart from it ([`decided_apart`]), as the author wrote them: the lists a scenario
/// sends with their deciding element first or last, or the same on every element, because no
/// element value the element's type admits was found to put beside it. Only the quantifiers a
/// guard writes over an input list, not those nested in a quantifier's body.
pub(crate) fn unspread_lists(
    ir: &EssIr,
    command: &ResolvedCommand,
    guard: &Predicate,
    input: &BTreeMap<String, Node>,
) -> Vec<String> {
    fn walk(
        ir: &EssIr,
        command: &ResolvedCommand,
        input: &BTreeMap<String, Node>,
        predicate: &Predicate,
        found: &mut Vec<String>,
    ) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(ir, command, input, child, found);
                }
            }
            Predicate::Not(inner) => walk(ir, command, input, inner, found),
            Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
                if let Some(over) = quantified.over.fact() {
                    if list_at(input, over).is_some()
                        && decided_apart(ir, command, input, over, predicate) == Some(false)
                    {
                        found.push(predicate.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    walk(ir, command, input, guard, &mut found);
    found
}

/// The first element each of `inputs` gives each of `lists`, at most [`MAX_FILLERS`] distinct ones.
fn first_elements<'l>(
    lists: &'l [FactPath],
    inputs: &[BTreeMap<String, Node>],
) -> BTreeMap<&'l FactPath, Vec<Node>> {
    let mut pool: BTreeMap<&FactPath, Vec<Node>> = BTreeMap::new();
    for list in lists {
        let values = pool.entry(list).or_default();
        for input in inputs {
            if let Some(first) = list_at(input, list).and_then(|items| items.first()) {
                if !values.contains(first) && values.len() < MAX_FILLERS {
                    values.push(first.clone());
                }
            }
        }
    }
    pool
}

/// The lists of `lists` inside the elements of `list`, shallowest first (`lists` is deepest first),
/// each with the segments below the element.
fn lists_inside<'l>(lists: &'l [FactPath], list: &FactPath) -> Vec<(&'l FactPath, Vec<String>)> {
    let depth = list.segments().len();
    lists
        .iter()
        .rev()
        .filter(|inner| {
            let at = inner.segments();
            at.len() > depth + 1 && at[..depth] == *list.segments() && at[depth] == "0"
        })
        .map(|inner| (inner, inner.segments()[depth + 1..].to_vec()))
        .collect()
}

/// `element` with each of its `inside` lists ([`lists_inside`]) holding the `rank`th value another
/// candidate has for it (`pool`). A filler is built with those lists empty; given one value, it
/// decides a quantifier over its own list too, which an empty list would not (`forall` over it
/// holds, `exists` fails), so [`decided_apart`] can read that one as the other quantifier.
fn fill_inside(
    element: &Node,
    inside: &[(&FactPath, Vec<String>)],
    pool: &BTreeMap<&FactPath, Vec<Node>>,
    rank: usize,
) -> Node {
    let mut element = element.clone();
    for (inner, below) in inside {
        if let Some(value) = pool.get(inner).and_then(|values| values.get(rank)) {
            if let Some(Node::Seq(items)) = descend_mut(&mut element, below) {
                *items = vec![value.clone()];
            }
        }
    }
    element
}

/// Each of `inputs` first with every list a quantifier walks that holds one element widened to
/// [`QUANTIFIED_ELEMENTS`], and then as it was (beyond10x/ess#240, correction 1).
///
/// A one-element list is decided by that element alone, so a target that reads only the first
/// element, only the last, or `forall` for `exists` answers every scenario the list decides as the
/// model does. Two widenings are tried: the element between two others, then three copies of it.
/// The elements either side are the ones built at positions 1 and 2 under the list, or, where
/// those do not decide each quantifier over the list apart from the middle element
/// ([`decided_apart`]) or the widened input is not admitted by its type, the values the other
/// candidates give the list's elements — which carry the guard's own literals and the type's
/// repair. Where a quantifier nested in the body walks a list of the element too, the fillers'
/// own lists are given a value the other candidates have for it, so a nested quantifier read as the
/// other quantifier answers differently (an empty list would not tell `forall` from `exists`). A
/// list no such pair serves is not widened that way. The copies serve a `forall` that
/// holds and an `exists` that fails, where the elements built apart would not all satisfy the
/// body. A widened candidate that does not decide the branch the original did is passed over, and
/// the original is tried next, so no branch is witnessed less than before. Only commands whose
/// guards walk an input list get them; the lists no guard walks, those a `distinct` shapes, and
/// those of another length keep their elements.
fn quantified_first(
    builder: &Builder<'_>,
    command: &ResolvedCommand,
    guards: &[&Predicate],
    inputs: Vec<BTreeMap<String, Node>>,
) -> Vec<BTreeMap<String, Node>> {
    let (lists, leaves) = quantified_lists(builder, guards);
    if lists.is_empty() {
        return inputs;
    }
    let ir = builder.ir;
    // The elements either side, built at positions 1 and 2 under the list so neither repeats the
    // deciding element built at position 0.
    let mut probe = builder.copy();
    let built: BTreeMap<&FactPath, (Node, Node)> = lists
        .iter()
        .filter_map(|list| {
            let of = builder.elements.get(list)?;
            let mut at = |position: &str| {
                probe
                    .value(of, &list.child(position), &BTreeMap::new(), 1, false)
                    .ok()
            };
            Some((list, (at("1")?, at("2")?)))
        })
        .collect();
    // The first element each candidate gives a list: the values the guard's literals and the
    // element type's repair made.
    let pool = first_elements(&lists, &inputs);
    let between = |input: &BTreeMap<String, Node>| {
        let mut input = input.clone();
        let mut changed = false;
        for list in &lists {
            let [element] = list_at(&input, list).map_or(&[][..], Vec::as_slice) else {
                continue;
            };
            let element = element.clone();
            let own: Vec<&(FactPath, Predicate)> =
                leaves.iter().filter(|(over, _)| over == list).collect();
            let mut pairs: Vec<(Node, Node)> = built.get(list).cloned().into_iter().collect();
            pairs.extend(
                pool.get(list)
                    .into_iter()
                    .flatten()
                    .map(|value| (value.clone(), value.clone())),
            );
            let inside = lists_inside(&lists, list);
            let filled = |element: &Node, rank: usize| fill_inside(element, &inside, &pool, rank);
            let ranks: Vec<Option<usize>> = if inside.is_empty() {
                vec![None]
            } else {
                std::iter::once(None)
                    .chain((0..MAX_FILLERS).map(Some))
                    .collect()
            };
            'pairs: for (before, after) in pairs {
                for rank in &ranks {
                    let (before, after) = match rank {
                        Some(rank) => (filled(&before, *rank), filled(&after, *rank)),
                        None => (before.clone(), after.clone()),
                    };
                    let mut trial = input.clone();
                    if let Some(items) = list_at_mut(&mut trial, list) {
                        *items = vec![before, element.clone(), after];
                    }
                    if own.iter().all(|(over, leaf)| {
                        decided_apart(ir, command, &trial, over, leaf) != Some(false)
                    }) && !admitted_inputs(ir, command, vec![trial.clone()]).is_empty()
                    {
                        input = trial;
                        changed = true;
                        break 'pairs;
                    }
                }
            }
        }
        changed.then_some(input)
    };
    let copies = |input: &BTreeMap<String, Node>| {
        let mut input = input.clone();
        let mut changed = false;
        for list in &lists {
            if let Some(items) = list_at_mut(&mut input, list) {
                if let [element] = items.as_slice() {
                    *items = vec![element.clone(); QUANTIFIED_ELEMENTS];
                    changed = true;
                }
            }
        }
        changed.then_some(input)
    };
    let mut out: Vec<BTreeMap<String, Node>> = Vec::with_capacity(inputs.len() * 3);
    for input in inputs {
        for wide in [between(&input), copies(&input)].into_iter().flatten() {
            if !out.contains(&wide) {
                out.push(wide);
            }
        }
        if !out.contains(&input) {
            out.push(input);
        }
    }
    out
}

/// Every list of the input a guard's `distinct` reads outside any quantifier — and, through the
/// quantifier bodies the search rebinds onto their first element, inside one — each with the key
/// its duplicate repeats and the lengths a guard's `.count` of it is compared at: the lists
/// [`Choice::Keyed`] shapes. In guard order, each once.
fn keyed_lists(builder: &Builder<'_>, guards: &[&Predicate]) -> Vec<KeyedList> {
    let mut found: Vec<KeyedList> = Vec::new();
    for guard in guards {
        for (distinct, scope) in guard.distincts() {
            if !scope.is_empty()
                || !builder.lists.contains(&distinct.over)
                || found.iter().any(|list| list.path == distinct.over)
            {
                continue;
            }
            let member = distinct
                .key
                .as_ref()
                .map(|key| key.segments()[1..].to_vec())
                .unwrap_or_default();
            let instant = distinct.key_kind == Some(DistinctKeyKind::Timestamp);
            let mut required = Vec::new();
            for held in count_lengths(guards, &distinct.over.child("count"), false) {
                if (2..=MAX_KEYED).contains(&held) && !required.contains(&held) {
                    required.push(held);
                }
            }
            found.push(KeyedList {
                path: distinct.over.clone(),
                repeat: Repeat { member, instant },
                required,
            });
        }
    }
    found
}

/// Why no list of the input a `distinct` among `guards` reads can be distinct at a length the
/// guards compare its `.count` with: its key is a `Boolean` or an enum with fewer values than that
/// length (`docs/design/expression-family-source22.md`, `distinct`: a finite key domain that cannot
/// supply enough unequal values is the named no-witness refusal). `None` where every such domain
/// is large enough, or no `.count` is compared. A caller asks only where no candidate decided the
/// branch, so the gap explains the refusal rather than predicting it.
pub(crate) fn exhausted_key_domain(
    ir: &EssIr,
    command: &ResolvedCommand,
    guards: &[&Predicate],
) -> Option<WitnessGap> {
    let mut expanded: Vec<Predicate> = guards.iter().map(|guard| (*guard).clone()).collect();
    for guard in guards {
        element_bodies(guard, &mut expanded);
    }
    let expanded: Vec<&Predicate> = expanded.iter().collect();
    for guard in &expanded {
        for (distinct, scope) in guard.distincts() {
            if !scope.is_empty() {
                continue;
            }
            let mut key = distinct.over.child("0");
            if let Some(by) = &distinct.key {
                for segment in &by.segments()[1..] {
                    key = key.child(segment);
                }
            }
            let Ok(resolved) =
                ess_compiler::expression::resolve_path(ir, &command.input, &key, "distinct key")
            else {
                continue;
            };
            let values = match (&resolved.variants, &resolved.terminal) {
                (Some(variants), _) => variants.len(),
                (
                    None,
                    ResolvedTypeRef::Primitive {
                        name: Primitive::Boolean,
                    },
                ) => 2,
                _ => continue,
            };
            let longest = count_lengths(&expanded, &distinct.over.child("count"), false)
                .into_iter()
                .filter(|held| *held >= 2)
                .max();
            if longest.is_some_and(|longest| longest > values) || values < 2 {
                return Some(WitnessGap {
                    path: distinct.over.to_string(),
                    type_ref: resolved.declared,
                    reason: "has fewer values than the length the guards require the list at, \
                             so no list of that length holds distinct keys",
                });
            }
        }
    }
    None
}

/// The value at `member` under `value`, which is `value` itself for no member.
fn member_at<'n>(value: &'n Node, member: &[String]) -> Option<&'n Node> {
    member.iter().try_fold(value, |at, segment| match at {
        Node::Map(fields) => fields.get(segment),
        _ => None,
    })
}

/// [`member_at`], to write.
fn member_at_mut<'n>(value: &'n mut Node, member: &[String]) -> Option<&'n mut Node> {
    member.iter().try_fold(value, |at, segment| match at {
        Node::Map(fields) => fields.get_mut(segment),
        _ => None,
    })
}

/// The instant `value` names, spelled with a `-05:00` offset rather than as written, or `None`
/// where it names none: a duplicate only an instant comparison finds.
fn respelled(value: &Node) -> Option<Node> {
    let Node::Text(text) = value else {
        return None;
    };
    let instant = Rfc3339Instant::parse_rfc3339(text)?;
    let local = instant.plus_elapsed(-5 * 3_600)?.to_rfc3339();
    let spelled = format!("{}-05:00", local.strip_suffix('Z')?);
    (spelled != *text && Rfc3339Instant::parse_rfc3339(&spelled) == Some(instant))
        .then_some(Node::Text(spelled))
}

/// `text` with every ASCII letter in the other case and every other character kept.
fn swap_ascii_case(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_ascii_uppercase() {
                character.to_ascii_lowercase()
            } else {
                character.to_ascii_uppercase()
            }
        })
        .collect()
}

/// A fold literal with one character changed: the same length, and equal under ASCII folding to
/// none of `members` — every literal the guards compare the path with — so it refutes
/// `equals_ignore_case`, and `in_ignore_case` even where changing one member's first character
/// lands on another (`web`, `xeb`, `yeb`). The first character is tried first, then each later
/// one, each with `x`, `y`, `z`, `q` and `j` in turn. `None` for the empty literal, which every
/// other text refutes already, and where no such change exists.
fn fold_refuting(literal: &str, members: &[String]) -> Option<String> {
    let characters: Vec<char> = literal.chars().collect();
    for index in 0..characters.len() {
        for replacement in ['x', 'y', 'z', 'q', 'j'] {
            if characters[index].eq_ignore_ascii_case(&replacement) {
                continue;
            }
            let mut changed = characters.clone();
            changed[index] = replacement;
            let changed: String = changed.into_iter().collect();
            if !members
                .iter()
                .any(|member| member.eq_ignore_ascii_case(&changed))
            {
                return Some(changed);
            }
        }
    }
    None
}

/// Per fold-guarded path, the input text that refutes the guards there by one character: the
/// refuting side of a case-insensitive guard, tried ahead of every other candidate so that it is
/// the witness the refuting branch is sent (beyond10x/ess#140).
fn fold_refutations_at(guards: &[&Predicate]) -> Vec<(FactPath, String)> {
    let mut found = Vec::new();
    for path in read_paths(guards) {
        let members = fold_literals_at(guards, &path);
        if let Some(changed) = members
            .first()
            .and_then(|literal| fold_refuting(literal, &members))
        {
            found.push((path, changed));
        }
    }
    found
}

/// The further witnesses a branch refuting `guard` is sent: [`unicode_refutations`], then the
/// [`trim_witnesses`] of its `trimmed` literals, of which the inner-space and U+00A0 ones refute it
/// (beyond10x/ess#532) and the caller keeps only the rows that still select the refuting branch.
pub(crate) fn refutations(guard: &Predicate) -> Vec<(FactPath, Node)> {
    let mut found = unicode_refutations(guard);
    found.extend(trim_witnesses(guard));
    found
}

/// Per fold-guarded path of `guard`, each literal in the case only Unicode folding equates with it
/// ([`unicode_refuting`]) — the further witness a refuting branch is sent so that a target folding
/// Unicode, not ASCII, fails the suite (beyond10x/ess#140).
pub(crate) fn unicode_refutations(guard: &Predicate) -> Vec<(FactPath, Node)> {
    let guards = [guard];
    let mut found = Vec::new();
    for path in read_paths(&guards) {
        let members = fold_literals_at(&guards, &path);
        for literal in &members {
            if let Some(text) = unicode_refuting(literal) {
                if !members
                    .iter()
                    .any(|member| member.eq_ignore_ascii_case(&text))
                {
                    found.push((path.clone(), Node::Text(text)));
                }
            }
        }
    }
    found
}

/// `text` padded the way a `trimmed` guard's accepting witness is (beyond10x/ess#532): a space
/// and a tab before it, a space after it, so a target that trims nothing, or only spaces, refuses
/// it.
fn trim_padded(text: &str) -> String {
    format!(" \t{text} ")
}

/// Per `trimmed`-guarded path of `guard`, the further witnesses each of its text literals gives
/// (beyond10x/ess#532, `docs/design/value-expressions.md` § E10), for every branch the guard
/// decides; the caller keeps only the rows that still select the branch it witnesses:
///
/// - the literal (in its other ASCII case, under a fold) between `\v\f` and `\r\n`, the ASCII
///   whitespace a trim of spaces and tabs alone, or Rust's `trim_ascii` (no `\v`), leaves;
/// - the literal with a space after its first character, which no trim removes;
/// - the literal between two U+00A0 NO-BREAK SPACEs, which only a target trimming Unicode spaces
///   (Go's `strings.TrimSpace`, TypeScript's `trim()`) removes.
///
/// A `trimmed` operator in a `forall` or `exists` body is reached through the body rebound onto the
/// first element of what it walks. Where it reads the element itself, each witness is a list of
/// that one text at the walked path, so a `forall` over a list its primary input leaves empty, and
/// so holds vacuously, is still sent the padded text.
pub(crate) fn trim_witnesses(guard: &Predicate) -> Vec<(FactPath, Node)> {
    /// Where a witness text goes: the leaf at the path, or the path's whole list, as its one element.
    #[derive(Clone)]
    enum At {
        Leaf(FactPath),
        List(FactPath),
    }
    fn walk(predicate: &Predicate, found: &mut Vec<(At, String, bool)>) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, found);
                }
            }
            Predicate::Not(inner) => walk(inner, found),
            Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
                // A test over the rows of an entity (beyond10x/ess#551) stands in selectors only,
                // never in a guard the trimmed witnesses are sent to.
                let Some(over) = quantified.over.fact() else {
                    return;
                };
                let element = over.child("0");
                let body = rebind(&quantified.body, &quantified.bind, &element);
                let mut inner = Vec::new();
                walk(&body, &mut inner);
                for (at, literal, fold) in inner {
                    let at = match at {
                        At::Leaf(path) if path == element => At::List(over.clone()),
                        other => other,
                    };
                    found.push((at, literal, fold));
                }
            }
            Predicate::Trimmed(inner) => {
                let Some(path) = inner.trimmed_subject() else {
                    return;
                };
                let (literals, fold): (Vec<&FactValue>, bool) = match &**inner {
                    Predicate::AnyOf { values, .. } => (values.iter().collect(), false),
                    Predicate::FoldMatch { values, .. } => (values.iter().collect(), true),
                    Predicate::TextMatch { value, .. } => {
                        (value.as_literal().into_iter().collect(), false)
                    }
                    _ => (Vec::new(), false),
                };
                for literal in literals.into_iter().filter_map(FactValue::as_text) {
                    found.push((At::Leaf(path.clone()), literal.to_owned(), fold));
                }
            }
            _ => {}
        }
    }
    let mut literals = Vec::new();
    walk(guard, &mut literals);
    let mut found = Vec::new();
    let mut push = |at: &At, text: String| {
        let row = match at {
            At::Leaf(path) => (path.clone(), Node::Text(text)),
            At::List(path) => (path.clone(), Node::Seq(vec![Node::Text(text)])),
        };
        if !found.contains(&row) {
            found.push(row);
        }
    };
    for (path, literal, fold) in &literals {
        let cased = if *fold {
            swap_ascii_case(literal)
        } else {
            literal.clone()
        };
        push(path, format!("\u{b}\u{c}{cased}\r\n"));
        let mut characters = literal.chars();
        if let Some(first) = characters.next() {
            let rest: String = characters.collect();
            if !rest.is_empty() {
                push(path, format!("{first} {rest}"));
            }
        }
        push(path, format!("\u{a0}{literal}\u{a0}"));
    }
    found
}

/// A fold literal in a case only Unicode folding equates with it: each non-ASCII letter in its
/// other case (`café` to `CAFÉ`), or — where it has none — its first `k` as U+212A KELVIN SIGN or
/// first `s` as U+017F LONG S, both of which Unicode case folding maps onto the ASCII letter. ASCII
/// folding compares every non-ASCII character as itself, so this refutes the guard, and a target
/// that folds Unicode — `strings.EqualFold`, `toLowerCase` — accepts it and fails the scenario.
/// `None` for a literal with no such character.
fn unicode_refuting(literal: &str) -> Option<String> {
    let other_case = |character: char| {
        let mapped: Vec<char> = if character.is_lowercase() {
            character.to_uppercase().collect()
        } else if character.is_uppercase() {
            character.to_lowercase().collect()
        } else {
            return None;
        };
        match mapped.as_slice() {
            &[single] if single != character => Some(single),
            _ => None,
        }
    };
    let mut changed = false;
    let swapped: String = literal
        .chars()
        .map(|character| {
            if character.is_ascii_uppercase() {
                return character.to_ascii_lowercase();
            }
            if character.is_ascii() {
                return character.to_ascii_uppercase();
            }
            match other_case(character) {
                Some(single) => {
                    changed = true;
                    single
                }
                None => character,
            }
        })
        .collect();
    if changed {
        return Some(swapped);
    }
    let at = literal.find(['k', 'K', 's', 'S'])?;
    let replaced = literal[at..].chars().next()?;
    let sign = if replaced.eq_ignore_ascii_case(&'k') {
        '\u{212A}'
    } else {
        '\u{017F}'
    };
    Some(format!("{}{sign}{}", &literal[..at], &literal[at + 1..]))
}

/// Every text literal a case-insensitive operator compares `path` with, in written order.
fn fold_literals_at(guards: &[&Predicate], path: &FactPath) -> Vec<String> {
    fn walk(predicate: &Predicate, path: &FactPath, found: &mut Vec<String>) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, path, found);
                }
            }
            Predicate::Not(inner) | Predicate::Trimmed(inner) => walk(inner, path, found),
            Predicate::FoldMatch {
                path: read, values, ..
            } if read == path => {
                found.extend(
                    values
                        .iter()
                        .filter_map(FactValue::as_text)
                        .map(str::to_owned),
                );
            }
            Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
                walk(&quantified.body, path, found);
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for guard in guards {
        walk(guard, path, &mut found);
    }
    found
}

/// One string-operator literal a predicate reads at a path, and whether it is read positively —
/// under an even number of `not`/`none`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TextRead {
    op: TextOp,
    literal: String,
    positive: bool,
}

/// The string-operator literals `predicate` reads at `path`, in written order.
fn text_reads(predicate: &Predicate, path: &FactPath, positive: bool, found: &mut Vec<TextRead>) {
    match predicate {
        Predicate::All(children) | Predicate::Any(children) => {
            for child in children {
                text_reads(child, path, positive, found);
            }
        }
        Predicate::Not(inner) => text_reads(inner, path, !positive, found),
        Predicate::Trimmed(inner) => text_reads(inner, path, positive, found),
        Predicate::TextMatch {
            path: read,
            op,
            value: TextOperand::Literal(FactValue::Text(literal)),
        } if read == path => found.push(TextRead {
            op: *op,
            literal: literal.clone(),
            positive,
        }),
        Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
            text_reads(&quantified.body, path, positive, found);
        }
        _ => {}
    }
}

/// Per guard, the string-operator literals it reads at `path`: `(op, L, positive)`, with a literal
/// the same guard also negates under the same operator never taken as positive.
fn text_matches_at(guards: &[&Predicate], path: &FactPath) -> Vec<Vec<TextRead>> {
    guards
        .iter()
        .map(|guard| {
            let mut reads = Vec::new();
            text_reads(guard, path, true, &mut reads);
            reads
        })
        .filter(|reads| !reads.is_empty())
        .collect()
}

/// The three layouts of one guard's (or one newtype invariant's) positive literals around `base`.
///
/// `P` is the longest positive `starts_with` literal, `S` the longest positive `ends_with`, and `C`
/// the positive `contains` literals in written order that neither of them nor an earlier one
/// already contains; a literal the same predicate negates under the same operator is never taken. The layouts are `P + C + b + S`, `P + b + C + S` — both keep the
/// path's own text, so rule 2 still tells two fields apart — and `P + C + S` where that is not
/// empty. Composing negated literals would build the value the guard refuses.
fn compositions(reads: &[TextRead], base: &str) -> Vec<String> {
    let negated = |op: TextOp, literal: &str| {
        reads
            .iter()
            .any(|read| !read.positive && read.op == op && read.literal == literal)
    };
    let taken = |read: &&TextRead| read.positive && !negated(read.op, &read.literal);
    // The longest, not the first: a later positive prefix that extends an earlier one
    // (`starts_with: A` beside `starts_with: AB`) is met only by a value built on the longer.
    let longest = |op: TextOp| {
        reads
            .iter()
            .filter(taken)
            .filter(|read| read.op == op)
            .map(|read| read.literal.as_str())
            .fold("", |kept, literal| {
                if literal.len() > kept.len() {
                    literal
                } else {
                    kept
                }
            })
    };
    let (prefix, suffix) = (longest(TextOp::StartsWith), longest(TextOp::EndsWith));
    let mut contained: Vec<&str> = Vec::new();
    for read in reads.iter().filter(taken) {
        let covered = prefix.contains(read.literal.as_str())
            || suffix.contains(read.literal.as_str())
            || contained
                .iter()
                .any(|kept| kept.contains(read.literal.as_str()));
        if read.op == TextOp::Contains && !covered {
            contained.push(&read.literal);
        }
    }
    let contained = contained.concat();
    if prefix.is_empty() && suffix.is_empty() && contained.is_empty() {
        return Vec::new();
    }
    // Not empty here, so the third layout is always tried.
    vec![
        format!("{prefix}{contained}{base}{suffix}"),
        format!("{prefix}{base}{contained}{suffix}"),
        format!("{prefix}{contained}{suffix}"),
    ]
}

/// The most characters, or list elements, a count witness is built with.
///
/// It covers the 64 keys of beyond10x/ess#104 and a column limit of 255; a scenario carrying a
/// 1025-character text costs about a kilobyte. A guard whose boundary lies above it is refused as
/// `ESS-SYNTH-018`, with the repair, rather than searched for
/// (`docs/design/string-alphabet-and-length.md`, section 4).
pub const MAX_COUNT_WITNESS: usize = 1024;

/// [`MAX_COUNT_WITNESS`], in the width a number witness compares at exactly.
const MAX_COUNT_WITNESS_U32: u32 = 1024;

/// The count ladders, the newtype-invariant ladders, and each list's element ladder.
///
/// A `.count` compared with a number is tried at the lengths either side of it (ess#104,
/// `story:count-guards-above-one-are-synthesized`): a text resized to each, a list of that many
/// elements. Invariant ladders come after the text ladders, so a leaf a guard already varies keeps
/// the guard's values first.
fn count_ladders(
    builder: &Builder<'_>,
    guards: &[&Predicate],
    ladders: &mut BTreeMap<FactPath, Vec<Choice>>,
) {
    let mut list_lengths: BTreeMap<FactPath, Vec<usize>> = BTreeMap::new();
    let mut map_lengths: BTreeMap<FactPath, Vec<usize>> = BTreeMap::new();
    for (parent, lengths) in byte_lengths(guards) {
        if builder.strings.contains(&parent) {
            text_bytes_ladder(builder, &parent, &lengths, ladders);
        }
    }
    for path in read_paths(guards) {
        let Some(parent) = counted(&path) else {
            continue;
        };
        if builder.strings.contains(&parent) {
            let lengths = count_lengths(guards, &path, true);
            text_length_ladder(builder, &parent, &lengths, ladders);
        } else if builder.lists.contains(&parent) {
            list_lengths
                .entry(parent)
                .or_default()
                .extend(count_lengths(guards, &path, false));
        } else if builder.maps.contains(&parent) {
            map_lengths
                .entry(parent)
                .or_default()
                .extend(count_lengths(guards, &path, false));
        }
    }
    invariant_ladders(builder, ladders);
    // A map's base holds one entry, so the empty map is its first alternative; only a map whose
    // count a guard reads is varied at all (beyond10x/ess#196).
    for (path, lengths) in map_lengths {
        let mut ladder = vec![Choice::Elements(0)];
        for held in lengths {
            let choice = Choice::Elements(held);
            if held != 1 && !ladder.contains(&choice) {
                ladder.push(choice);
            }
        }
        ladders.insert(path, ladder);
    }
    let read_by_distinct = keyed_lists(builder, guards);
    for path in &builder.lists {
        // One element first, as unit A1 built it; length 0 is the base `[]`.
        let mut ladder = vec![Choice::Elements(1)];
        for &held in list_lengths.get(path).map_or(&[][..], Vec::as_slice) {
            let choice = Choice::Elements(held);
            if held > 1 && !ladder.contains(&choice) {
                ladder.push(choice);
            }
        }
        // A list a `distinct` reads is also tried as the duplicate [`decisive_first`] builds —
        // three elements, the last repeating the first one's key, at each length a guard's
        // `.count` of it requires as well — so a candidate that holds the duplicate also holds the
        // values the other guards' ladders choose, which `decisive_first`'s lists, shaped over the
        // base, do not.
        if let Some(list) = read_by_distinct.iter().find(|list| &list.path == path) {
            for held in std::iter::once(3).chain(list.required.iter().copied()) {
                let choice = Choice::Keyed(Keyed {
                    held,
                    repeat: Some(list.repeat.clone()),
                });
                if !ladder.contains(&choice) {
                    ladder.push(choice);
                }
            }
        }
        ladders.insert(path.clone(), ladder);
    }
}

/// The byte lengths each text a guard measures with `{utf8_bytes: <parent>}` is tried at
/// (`docs/design/expression-family-source22.md`, "String `.utf8_bytes`"): `.count`'s rule in bytes —
/// `⌊v⌋`, `⌊v⌋ + 1` and `⌊v⌋ − 1` for each numeric literal `v` it is compared with, negatives,
/// repeats and lengths past [`MAX_COUNT_WITNESS`] dropped — and either side of [`BASE_NUMBER`] where
/// it is compared only with another fact, whose own ladder decides the rest. Keyed by the parent.
fn byte_lengths(guards: &[&Predicate]) -> BTreeMap<FactPath, Vec<usize>> {
    fn walk(predicate: &Predicate, found: &mut BTreeMap<FactPath, Vec<f64>>) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, found);
                }
            }
            Predicate::Not(inner) => walk(inner, found),
            Predicate::Compare { left, right, .. } => {
                for (operand, other) in [(left, right), (right, left)] {
                    // A byte length only: a function of a fact (ess/27) has no length to resize.
                    let Operand::Derived(
                        derived @ ess_primitives::predicate::Derived::Utf8Bytes(_),
                    ) = operand
                    else {
                        continue;
                    };
                    let values = found.entry(derived.parent().clone()).or_default();
                    match other {
                        Operand::Literal(value) => {
                            values.extend(value.as_number().map(Number::get));
                        }
                        Operand::Fact(_) | Operand::Derived(_) | Operand::Offset(_) => {
                            values.push(BASE_NUMBER);
                        }
                    }
                }
            }
            Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
                walk(&quantified.body, found);
            }
            _ => {}
        }
    }
    let mut found = BTreeMap::new();
    for guard in guards {
        walk(guard, &mut found);
    }
    found
        .into_iter()
        .map(|(parent, values)| {
            let mut lengths = Vec::new();
            for value in values {
                let floor = value.floor();
                for candidate in [floor, floor + 1.0, floor - 1.0] {
                    if !(0.0..=f64::from(MAX_COUNT_WITNESS_U32)).contains(&candidate) {
                        continue;
                    }
                    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                    let length = candidate as usize;
                    if !lengths.contains(&length) {
                        lengths.push(length);
                    }
                }
            }
            (parent, lengths)
        })
        .collect()
}

/// The text at `path` resized to each of `lengths` UTF-8 bytes, appended to the ladder already
/// there; [`text_length_ladder`]'s rule, in bytes.
///
/// Each length is tried first as text whose bytes outnumber its scalar values and its UTF-16 code
/// units — U+1F600 (four bytes, one scalar, two units) where it fits, `é` (two bytes, one scalar)
/// where only that does — and then in the text's own characters, so a target that counts anything
/// but bytes decides a witnessed branch differently, and an alphabet that admits neither still has
/// the text's own characters, which [`admitted_inputs`] keeps.
///
/// Under a declared alphabet only the variants it admits join the ladder. A variant it refuses is
/// never sent, and on the ladder it took a candidate's place: two such texts beside each other cut
/// the bounded search before it reached the plain variant one guard child needs (`name.utf8_bytes >
/// 256` beside `alias`'s own children, refused as `ESS-SYNTH-022`; an adopter report, wave D335).
fn text_bytes_ladder(
    builder: &Builder<'_>,
    path: &FactPath,
    lengths: &[usize],
    ladders: &mut BTreeMap<FactPath, Vec<Choice>>,
) {
    let Some((Leaf::Text, Node::Text(base))) = builder.leaves.get(path) else {
        return;
    };
    let plain = builder
        .plain_texts
        .get(path)
        .map_or(base.as_str(), String::as_str);
    let alphabet = builder.alphabets.get(path);
    let admitted = |text: &str| {
        alphabet.is_none_or(|alphabet| text.chars().all(|character| alphabet.contains(character)))
    };
    let ladder = ladders.entry(path.clone()).or_default();
    let mut sources = vec![base.clone()];
    sources.extend(ladder.iter().filter_map(|choice| match choice {
        Choice::Value(Node::Text(text)) => Some(text.clone()),
        _ => None,
    }));
    for source in &sources {
        for &length in lengths {
            for text in resize_bytes(source, length, plain) {
                if !admitted(&text) {
                    continue;
                }
                let node = Node::Text(text);
                if node != Node::Text(base.clone())
                    && !ladder.contains(&Choice::Value(node.clone()))
                {
                    ladder.push(Choice::Value(node));
                }
            }
        }
    }
    if ladder.is_empty() {
        ladders.remove(path);
    }
}

/// `text` at exactly `length` UTF-8 bytes, never cutting a scalar: first led by one wide scalar
/// (U+1F600 where four bytes fit, else `é` where two do), then in `text`'s own characters — or
/// `plain`'s where it has none — cycled from its start, closed with the narrowest of them that
/// still fits. Where no character fits the last bytes the variant is not built.
fn resize_bytes(text: &str, length: usize, plain: &str) -> Vec<String> {
    let own: Vec<char> = if text.is_empty() {
        plain.chars().collect()
    } else {
        text.chars().collect()
    };
    let narrowest = own
        .iter()
        .copied()
        .min_by_key(|character| character.len_utf8())
        .unwrap_or('a');
    let fill = |mut out: String| -> Option<String> {
        let mut cycle = own.iter().copied().cycle();
        while out.len() < length && !own.is_empty() {
            let next = cycle.next().unwrap_or(narrowest);
            let wanted = length - out.len();
            if next.len_utf8() <= wanted {
                out.push(next);
            } else if narrowest.len_utf8() <= wanted {
                out.push(narrowest);
            } else {
                return None;
            }
        }
        while out.len() < length {
            out.push('a');
        }
        Some(out)
    };
    let mut found = Vec::new();
    let lead = if length >= 4 {
        Some('\u{1F600}')
    } else if length >= 2 {
        Some('\u{e9}')
    } else {
        None
    };
    if let Some(wide) = lead {
        found.extend(fill(wide.to_string()));
    }
    if let Some(own_text) = fill(String::new()) {
        if !found.contains(&own_text) {
            found.push(own_text);
        }
    }
    // Packed with the widest scalars that fit, so a text is short in scalars and long in bytes at
    // once: what a guard reading `.count` and `.utf8_bytes` of one text needs to see them disagree
    // (eight bytes in two scalars, `😀😀`).
    if length >= 2 {
        let mut packed = "\u{1F600}".repeat(length / 4);
        packed.push_str(match length % 4 {
            3 => "\u{20ac}",
            2 => "\u{e9}",
            1 => "a",
            _ => "",
        });
        if !found.contains(&packed) {
            found.push(packed);
        }
    }
    found
}

/// The witnesses tried for two byte lengths compared with each other, as `(left, right)`: one side
/// wide and the other narrow at the lengths that decide every operator — equal in bytes and not in
/// scalars (`é` and `ab`), and apart in bytes and equal or reversed in scalars (`😀` against `a` and
/// against `abc`) — so a target counting anything but bytes decides one of them differently.
const WIDE_NARROW: [(&str, usize); 3] = [("\u{e9}", 2), ("\u{1F600}", 1), ("\u{1F600}", 3)];

/// Every pair of texts the guards compare by their UTF-8 byte lengths, `{utf8_bytes: p} <op>
/// {utf8_bytes: q}`, in the order they are written.
fn byte_length_pairs(guards: &[&Predicate]) -> Vec<(FactPath, FactPath)> {
    fn walk(predicate: &Predicate, found: &mut Vec<(FactPath, FactPath)>) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, found);
                }
            }
            Predicate::Not(inner) => walk(inner, found),
            Predicate::Compare {
                left: Operand::Derived(left @ ess_primitives::predicate::Derived::Utf8Bytes(_)),
                right: Operand::Derived(right @ ess_primitives::predicate::Derived::Utf8Bytes(_)),
                ..
            } if left.parent() != right.parent() => {
                let pair = (left.parent().clone(), right.parent().clone());
                if !found.contains(&pair) {
                    found.push(pair);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for guard in guards {
        walk(guard, &mut found);
    }
    found
}

/// The overrides [`WIDE_NARROW`] spells for each pair of [`byte_length_pairs`], each way round: the
/// narrow side in the text's own characters where they are single bytes.
fn wide_narrow_pairs(
    builder: &Builder<'_>,
    guards: &[&Predicate],
) -> Vec<BTreeMap<FactPath, Choice>> {
    let narrow = |path: &FactPath, length: usize| {
        let Some((Leaf::Text, Node::Text(base))) = builder.leaves.get(path) else {
            return None;
        };
        let plain = builder
            .plain_texts
            .get(path)
            .map_or(base.as_str(), String::as_str);
        resize_bytes(base, length, plain)
            .into_iter()
            .find(|text| text.is_ascii())
    };
    let mut found = Vec::new();
    for (left, right) in byte_length_pairs(guards) {
        if !builder.strings.contains(&left) || !builder.strings.contains(&right) {
            continue;
        }
        for (wide, length) in WIDE_NARROW {
            for (wide_path, narrow_path) in [(&left, &right), (&right, &left)] {
                let Some(narrow_text) = narrow(narrow_path, length) else {
                    continue;
                };
                found.push(BTreeMap::from([
                    (
                        wide_path.clone(),
                        Choice::Value(Node::Text(wide.to_owned())),
                    ),
                    (narrow_path.clone(), Choice::Value(Node::Text(narrow_text))),
                ]));
            }
        }
    }
    found
}

/// `inputs` led by one input per [`wide_narrow_pairs`] pair, then one per [`wide_texts`] text, each
/// the base with those texts changed.
fn wide_first(
    builder: &mut Builder<'_>,
    command: &ResolvedCommand,
    guards: &[&Predicate],
    inputs: &mut Vec<BTreeMap<String, Node>>,
) -> Result<(), WitnessGap> {
    let mut wide = Vec::new();
    let mut overrides = wide_narrow_pairs(builder, guards);
    overrides.extend(
        wide_texts(builder, guards)
            .into_iter()
            .map(|(path, text)| BTreeMap::from([(path, Choice::Value(Node::Text(text)))])),
    );
    for changed in overrides {
        let input = builder.input(command, &changed)?;
        if !wide.contains(&input) {
            wide.push(input);
        }
    }
    // Only an input its declared types admit leads: one [`admitted_inputs`] drops later is never
    // sent, and in front it pushed a sendable candidate past [`MAX_CANDIDATES`] (an alphabet that
    // admits no wide scalar; an adopter report, wave D335).
    let mut wide = admitted_inputs(builder.ir, command, wide);
    if !wide.is_empty() {
        inputs.retain(|input| !wide.contains(input));
        wide.append(inputs);
        *inputs = wide;
        inputs.truncate(MAX_CANDIDATES);
    }
    Ok(())
}

/// For each text the guards measure in UTF-8 bytes and each length they decide it at, the text at
/// that length led by a wide scalar ([`resize_bytes`]'s first variant), where it has one.
fn wide_texts(builder: &Builder<'_>, guards: &[&Predicate]) -> Vec<(FactPath, String)> {
    let mut found = Vec::new();
    for (parent, lengths) in byte_lengths(guards) {
        let Some((Leaf::Text, Node::Text(base))) = builder.leaves.get(&parent) else {
            continue;
        };
        if !builder.strings.contains(&parent) {
            continue;
        }
        let plain = builder
            .plain_texts
            .get(&parent)
            .map_or(base.as_str(), String::as_str);
        for length in lengths {
            if let Some(text) = resize_bytes(base, length, plain)
                .into_iter()
                .find(|text| !text.is_ascii())
            {
                found.push((parent.clone(), text));
            }
        }
    }
    found
}

/// The path `path` counts, when it reads `<parent>.count`.
fn counted(path: &FactPath) -> Option<FactPath> {
    let (last, parent) = path.segments().split_last()?;
    (last == "count" && !parent.is_empty()).then(|| FactPath::from_segments(parent))
}

/// The lengths a `.count` read at `path` is tried at: `⌊v⌋`, `⌊v⌋ + 1` and `⌊v⌋ − 1` for each
/// numeric literal `v` it is compared with, the number rule clipped to lengths — negatives and
/// repeats dropped, nothing above [`MAX_COUNT_WITNESS`].
///
/// A text count compared only with another fact is tried either side of [`BASE_NUMBER`], the value
/// every number witness starts at, so the other fact's own ladder decides the rest. A list keeps
/// the literal-only rule unit A1's suites were built under.
fn count_lengths(guards: &[&Predicate], path: &FactPath, against_facts: bool) -> Vec<usize> {
    let mut values: Vec<f64> = literals_at(guards, path)
        .iter()
        .filter_map(FactValue::as_number)
        .map(Number::get)
        .collect();
    if values.is_empty() && against_facts && compared_with_a_fact(guards, path) {
        values.push(BASE_NUMBER);
    }
    let mut lengths = Vec::new();
    for value in values {
        let floor = value.floor();
        for candidate in [floor, floor + 1.0, floor - 1.0] {
            if !(0.0..=f64::from(MAX_COUNT_WITNESS_U32)).contains(&candidate) {
                continue;
            }
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let length = candidate as usize;
            if !lengths.contains(&length) {
                lengths.push(length);
            }
        }
    }
    lengths
}

/// Whether some guard compares `path` with another fact.
fn compared_with_a_fact(guards: &[&Predicate], path: &FactPath) -> bool {
    fn walk(predicate: &Predicate, path: &FactPath) -> bool {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                children.iter().any(|child| walk(child, path))
            }
            Predicate::Not(inner) => walk(inner, path),
            Predicate::Compare { left, right, .. } => matches!(
                (left, right),
                (Operand::Fact(read), Operand::Fact(_)) | (Operand::Fact(_), Operand::Fact(read))
                    if read == path
            ),
            Predicate::Forall(quantified) | Predicate::Exists(quantified) => {
                walk(&quantified.body, path)
            }
            _ => false,
        }
    }
    guards.iter().any(|guard| walk(guard, path))
}

/// The text at `path` resized to each of `lengths`, appended to the ladder already there.
///
/// Each resize is taken from the base and then from every alternative already on the ladder, in
/// ladder order, so a length guard and a prefix guard on one path can be met by one value.
fn text_length_ladder(
    builder: &Builder<'_>,
    path: &FactPath,
    lengths: &[usize],
    ladders: &mut BTreeMap<FactPath, Vec<Choice>>,
) {
    let Some((Leaf::Text, Node::Text(base))) = builder.leaves.get(path) else {
        return;
    };
    let plain = builder
        .plain_texts
        .get(path)
        .map_or(base.as_str(), String::as_str);
    let ladder = ladders.entry(path.clone()).or_default();
    let mut sources = vec![base.clone()];
    sources.extend(ladder.iter().filter_map(|choice| match choice {
        Choice::Value(Node::Text(text)) => Some(text.clone()),
        _ => None,
    }));
    for source in &sources {
        for &length in lengths {
            let node = Node::Text(resize(source, length, plain));
            if node != Node::Text(base.clone()) && !ladder.contains(&Choice::Value(node.clone())) {
                ladder.push(Choice::Value(node));
            }
        }
    }
    if ladder.is_empty() {
        ladders.remove(path);
    }
}

/// `text` at exactly `length` Unicode scalar values: its first `length` when it has that many,
/// otherwise its own characters cycled from its start, and `plain` cycled when it is empty.
///
/// Every character of the result is one of `text`'s, or of `plain`'s, so a text inside an alphabet
/// stays inside it and one outside it stays outside it, to be dropped by [`admitted_inputs`].
fn resize(text: &str, length: usize, plain: &str) -> String {
    let own: Vec<char> = text.chars().collect();
    let cycled: Vec<char> = if own.is_empty() {
        plain.chars().collect()
    } else {
        own
    };
    if cycled.is_empty() {
        return String::new();
    }
    cycled.iter().copied().cycle().take(length).collect()
}

/// `text` mapped into `alphabet` (rule 2 under an alphabet): a character the alphabet holds is
/// kept, and every other character `c` becomes `alphabet[c mod |alphabet|]`.
///
/// Keeps the path's own characters wherever the alphabet allows, so an alphabet that admits the
/// path text leaves the witness unchanged.
fn into_alphabet(text: &str, alphabet: &str) -> String {
    let characters: Vec<char> = alphabet.chars().collect();
    if characters.is_empty() {
        return text.to_owned();
    }
    text.chars()
        .map(|character| {
            if characters.contains(&character) {
                character
            } else {
                characters[u32::from(character) as usize % characters.len()]
            }
        })
        .collect()
}

/// The effective alphabet of the newtype chain `type_ref` is declared through, if any layer
/// declares one — `ess-domain`'s intersection, so the witness and validation agree.
fn chain_alphabet(ir: &EssIr, type_ref: &ResolvedTypeRef) -> Option<String> {
    let mut alphabets = Vec::new();
    let mut current = type_ref;
    for _ in 0..=MAX_TYPE_DEPTH {
        match current {
            ResolvedTypeRef::Optional { of } => current = of,
            ResolvedTypeRef::Declared { name } => match &ir.named_type(name).body {
                ResolvedBody::Newtype { of, alphabet, .. } => {
                    if let Some(alphabet) = alphabet {
                        alphabets.push(alphabet.as_str());
                    }
                    current = of;
                }
                _ => break,
            },
            _ => break,
        }
    }
    ess_domain::types::effective_alphabet(alphabets)
}

/// The effective prefix of the newtype chain `type_ref` is declared through: the longest any layer
/// declares, which `ess-domain` holds every other layer's prefix to be a prefix of.
fn chain_prefix(ir: &EssIr, type_ref: &ResolvedTypeRef) -> Option<String> {
    let mut longest: Option<&str> = None;
    let mut current = type_ref;
    for _ in 0..=MAX_TYPE_DEPTH {
        match current {
            ResolvedTypeRef::Optional { of } => current = of,
            ResolvedTypeRef::Declared { name } => match &ir.named_type(name).body {
                ResolvedBody::Newtype { of, prefix, .. } => {
                    if let Some(prefix) = prefix.as_deref() {
                        if longest.is_none_or(|held| prefix.chars().count() > held.chars().count())
                        {
                            longest = Some(prefix);
                        }
                    }
                    current = of;
                }
                _ => break,
            },
            _ => break,
        }
    }
    longest.map(str::to_owned)
}

/// `text` as a value of a type whose values start with `prefix` (rule 2 under a prefix): itself
/// where it already starts with it, otherwise the prefix followed by it, so the path's own text
/// still tells two fields apart.
fn with_prefix(text: &str, prefix: &str) -> String {
    if text.starts_with(prefix) {
        text.to_owned()
    } else {
        format!("{prefix}{text}")
    }
}

/// Ladders for the leaves no guard reads whose own type refuses their base witness.
///
/// Without a value the type admits, no candidate survives [`admitted_inputs`] and no branch has a
/// witness. The values tried are the type's own invariant literals, laid out as a guard's are.
/// `witness` where the type of the leaf at `path` admits it; otherwise the first value of the
/// [`invariant_ladders`] ladder drawn from `witness` as the leaf's base that the type admits and
/// that is not `example`; `None` where there is neither.
///
/// A six-byte code whose example is `ABC123` has the witness `code`, which its type refuses; the
/// ladder resizes it to six bytes, `codeco`, which refutes `code != "ABC123"` and is admitted.
fn admitted_witness(
    builder: &Builder<'_>,
    path: &FactPath,
    witness: &Node,
    example: &Node,
) -> Option<Node> {
    let invariants = builder.invariants.get(path).map_or(&[][..], Vec::as_slice);
    let alphabet = builder.alphabets.get(path);
    if admits_base(invariants, alphabet, witness) {
        return Some(witness.clone());
    }
    let mut probe = builder.copy();
    probe.leaves.get_mut(path)?.1 = witness.clone();
    let mut ladders = BTreeMap::new();
    invariant_ladders(&probe, &mut ladders);
    ladders
        .remove(path)?
        .into_iter()
        .find_map(|choice| match choice {
            Choice::Value(node) if &node != example && admits_base(invariants, alphabet, &node) => {
                Some(node)
            }
            _ => None,
        })
}

fn invariant_ladders(builder: &Builder<'_>, ladders: &mut BTreeMap<FactPath, Vec<Choice>>) {
    let value = FactPath::new("value").expect("the newtype pseudo-field is a fact path");
    for (path, invariants) in &builder.invariants {
        let Some((leaf, at_base)) = builder.leaves.get(path) else {
            continue;
        };
        // A path a guard already gave a ladder keeps it, and the invariant's values follow it
        // (beyond10x/ess#809): a guard-read leaf whose base its type refuses needs both.
        if admits_base(invariants, builder.alphabets.get(path), at_base) {
            continue;
        }
        let declared: Vec<&Predicate> = invariants.iter().collect();
        let mut alternatives = alternatives(
            leaf,
            at_base,
            &literals_at(&declared, &value),
            ordered_at(&declared, &value),
        );
        if let (Leaf::Text, Node::Text(base)) = (leaf, at_base) {
            let mut joint = Vec::new();
            for invariant in invariants {
                let mut reads = Vec::new();
                text_reads(invariant, &value, true, &mut reads);
                for text in compositions(&reads, base) {
                    let node = Node::Text(text);
                    if &node != at_base && !alternatives.contains(&node) {
                        alternatives.push(node);
                    }
                }
                joint.extend(reads);
            }
            // The affixes of every conjunct at once: a prefix and a suffix declared apart are met
            // only by one value holding both (`AZ` under `starts_with: A` and `ends_with: Z`).
            for text in compositions(&joint, base) {
                let node = Node::Text(text);
                if &node != at_base && !alternatives.contains(&node) {
                    alternatives.push(node);
                }
            }
        }
        if !alternatives.is_empty() {
            let ladder = ladders.entry(path.clone()).or_default();
            for node in alternatives {
                let choice = Choice::Value(node);
                if !ladder.contains(&choice) {
                    ladder.push(choice);
                }
            }
        }
        // The same length rule as a guard's, for an invariant over `value.count`.
        if builder.strings.contains(path) {
            let lengths = count_lengths(&declared, &value.child("count"), true);
            text_length_ladder(builder, path, &lengths, ladders);
            // And for one over `{utf8_bytes: value}`, in bytes.
            if let Some(lengths) = byte_lengths(&declared).get(&value) {
                text_bytes_ladder(builder, path, lengths, ladders);
            }
        }
        // Each value above meets one conjunct of the invariant: a literal, a composition of an
        // affix, a length. A resize of a composition can meet them all (`QI` under a length window
        // and the prefix `Q`), but it sits late, and the bounded walk varies this leaf beside
        // every other: the values the whole invariant admits go first, each keeping its order
        // (the length-beside-prefix follow-up of beyond10x/ess#809).
        if let Some(ladder) = ladders.get_mut(path) {
            let alphabet = builder.alphabets.get(path);
            let (admitted, refused): (Vec<Choice>, Vec<Choice>) =
                std::mem::take(ladder).into_iter().partition(|choice| {
                    matches!(choice, Choice::Value(node) if admits_base(invariants, alphabet, node))
                });
            ladder.extend(admitted);
            ladder.extend(refused);
        }
    }
}

/// Moves the base of each leaf no guard reads, whose own type refuses its base witness, onto the
/// first value of its [`invariant_ladders`] ladder the type admits
/// (<https://github.com/beyond10x/ess/issues/511>).
///
/// Such a leaf is varied only to reach a value its type admits, and its ladder sits wherever its
/// path falls in name order. Where it falls late, the bounded walk varies it slowest: every
/// candidate before the walk reaches an admitted value holds the refused base, and
/// [`admitted_inputs`] drops them all, so the leaves guards read are tried only in the few
/// combinations left over. Grounded first, the leaf holds an admitted value in every candidate
/// and has no ladder, so the walk spends the whole bound on what the guards read.
///
/// The value is the one the walk reached first, so the admitted candidates begin with the same
/// inputs they began with before. A leaf a guard reads, at, under or above its path, keeps its
/// base and its ladder.
fn ground_invariants(
    builder: &mut Builder<'_>,
    command: &ResolvedCommand,
    read: &BTreeSet<FactPath>,
) -> Result<(), WitnessGap> {
    let related = |path: &FactPath| {
        read.iter().any(|read| {
            read.segments().starts_with(path.segments())
                || path.segments().starts_with(read.segments())
        })
    };
    let mut ladders = BTreeMap::new();
    invariant_ladders(builder, &mut ladders);
    let mut grounded = BTreeMap::new();
    for (path, ladder) in ladders {
        if related(&path) || builder.fixed.contains_key(&path) {
            continue;
        }
        let invariants = builder.invariants.get(&path).map_or(&[][..], Vec::as_slice);
        let alphabet = builder.alphabets.get(&path);
        let admitted = ladder.into_iter().find_map(|choice| match choice {
            Choice::Value(node) if admits_base(invariants, alphabet, &node) => Some(node),
            _ => None,
        });
        if let Some(node) = admitted {
            grounded.insert(path, Choice::Value(node));
        }
    }
    if !grounded.is_empty() {
        builder.fixed.extend(grounded);
        // Recorded again, so every ladder is built from the grounded base.
        builder.input(command, &BTreeMap::new())?;
    }
    Ok(())
}

/// `read` moved under `prefix`: `start` under `window` is `window.start`.
fn joined(prefix: &FactPath, read: &FactPath) -> FactPath {
    let mut moved = prefix.clone();
    for segment in read.segments() {
        moved = moved.child(segment);
    }
    moved
}

/// Every pair of facts a guard compares with each other, with the operator, in the order the
/// guards write them.
fn fact_comparisons(guards: &[&Predicate]) -> Vec<(FactPath, CompareOp, FactPath)> {
    fn walk(predicate: &Predicate, found: &mut Vec<(FactPath, CompareOp, FactPath)>) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, found);
                }
            }
            Predicate::Not(inner) => walk(inner, found),
            Predicate::Compare {
                left: Operand::Fact(left),
                op,
                right: Operand::Fact(right),
                ..
            } => {
                let triple = (left.clone(), *op, right.clone());
                if !found.contains(&triple) {
                    found.push(triple);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for guard in guards {
        walk(guard, &mut found);
    }
    found
}

/// For each comparison between two leaves of the input — `owner == ticket.owner` — each side tried
/// at the other's base as well (beyond10x/ess#234); with `ordered`, for an order between two numbers
/// — `low < high` — also at the other's base plus and minus one.
///
/// Rule 2 gives two fields two different texts, so no literal of the guard and no value either
/// side is otherwise tried at makes them equal. The other side's base does. An order is met by the
/// neighbours of the other side's base, which move with the instance as that base does (rule 5), so
/// two instances do not share the value that met it. Every leaf the comparison does not read keeps
/// its own witness. `ordered` is the invariants' ([`repair`]); a guard's order between two facts
/// keeps the ladder it had.
fn equality_copies(
    builder: &Builder<'_>,
    guards: &[&Predicate],
    ordered: bool,
    ladders: &mut BTreeMap<FactPath, Vec<Choice>>,
) {
    for (left, op, right) in fact_comparisons(guards) {
        let equality = matches!(op, CompareOp::Eq | CompareOp::Ne);
        if !equality && !ordered {
            continue;
        }
        for (to, from) in [(&left, &right), (&right, &left)] {
            let (Some((to_leaf, to_base)), Some((from_leaf, from_base))) =
                (builder.leaves.get(to), builder.leaves.get(from))
            else {
                continue;
            };
            if std::mem::discriminant(to_leaf) != std::mem::discriminant(from_leaf) {
                continue;
            }
            let mut values = vec![from_base.clone()];
            if let (false, Leaf::Number { .. }, Node::Number(number)) =
                (equality, to_leaf, from_base)
            {
                values.extend(
                    [number.get() + 1.0, number.get() - 1.0]
                        .into_iter()
                        .filter_map(|value| Number::new(value).ok())
                        .map(Node::Number),
                );
            }
            let ladder = ladders.entry(to.clone()).or_default();
            for value in values {
                let choice = Choice::Value(value);
                if choice != Choice::Value(to_base.clone()) && !ladder.contains(&choice) {
                    ladder.push(choice);
                }
            }
            if ladder.is_empty() {
                ladders.remove(to);
            }
        }
    }
}

/// Every comparison of a fact with one constant offset of another, in the order the guards write
/// them (`docs/design/expression-family-source22.md`, A2).
fn offset_comparisons(
    guards: &[&Predicate],
) -> Vec<(FactPath, ess_primitives::predicate::OffsetOperand)> {
    fn walk(
        predicate: &Predicate,
        found: &mut Vec<(FactPath, ess_primitives::predicate::OffsetOperand)>,
    ) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, found);
                }
            }
            Predicate::Not(inner) => walk(inner, found),
            Predicate::Compare {
                left: Operand::Fact(left),
                right: Operand::Offset(offset),
                ..
            } => {
                let pair = (left.clone(), offset.clone());
                if !found.contains(&pair) {
                    found.push(pair);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for guard in guards {
        walk(guard, &mut found);
    }
    found
}

/// For each comparison `left <op> base ± k` between two leaves of the input, each side tried at the
/// boundary the other side's base makes and one unit either side of it
/// (`docs/design/expression-family-source22.md`, A2): `left` at `base ± k`, `base` at `left ∓ k`.
/// Synthesis composes the two sides' candidates rather than solving an equation; an `Integer` moves
/// by one, a `Timestamp` by one second, and a value its type cannot hold — past `i64`, past what a
/// `date-time` spells — is not tried. A command with no offset keeps its ladders.
fn offset_copies(
    builder: &Builder<'_>,
    guards: &[&Predicate],
    ladders: &mut BTreeMap<FactPath, Vec<Choice>>,
) {
    use ess_primitives::predicate::{OffsetMagnitude, OffsetOperand};
    // `from ± k` and one unit either side, as the nodes a leaf of `leaf` holds.
    let boundary = |offset: &OffsetOperand, leaf: &Leaf, from: &Node| -> Vec<Node> {
        match (offset.magnitude, leaf, from) {
            (OffsetMagnitude::Integer(_), Leaf::Number { .. }, Node::Number(number)) => {
                let Some(bound) = number.as_i64().and_then(|value| offset.integer_at(value)) else {
                    return Vec::new();
                };
                [bound, bound - 1, bound + 1]
                    .into_iter()
                    .filter_map(|value| i64::try_from(value).ok())
                    .map(|value| Node::Number(Number::from(value)))
                    .collect()
            }
            (OffsetMagnitude::ElapsedSeconds { .. }, Leaf::Timestamp, Node::Text(text)) => {
                let Some(bound) =
                    Rfc3339Instant::parse_rfc3339(text).and_then(|value| offset.instant_at(value))
                else {
                    return Vec::new();
                };
                [0, -1, 1]
                    .into_iter()
                    .filter_map(|step| bound.plus_elapsed(step))
                    .map(|value| Node::Text(value.to_rfc3339()))
                    .collect()
            }
            _ => Vec::new(),
        }
    };
    for (left, offset) in offset_comparisons(guards) {
        let (Some((left_leaf, left_base)), Some((base_leaf, base_base))) =
            (builder.leaves.get(&left), builder.leaves.get(&offset.base))
        else {
            continue;
        };
        // The base read back from the left: the same offset the other way.
        let inverse = offset.reversed(left.clone());
        for (to, to_leaf, to_base, values) in [
            (
                &left,
                left_leaf,
                left_base,
                boundary(&offset, left_leaf, base_base),
            ),
            (
                &offset.base,
                base_leaf,
                base_base,
                boundary(&inverse, base_leaf, left_base),
            ),
        ] {
            // Tried first: the boundary is what decides the comparison, so the first candidate
            // that takes a branch the offset guards takes it at the boundary, not a day away.
            let ladder = ladders.entry(to.clone()).or_default();
            let mut first: Vec<Choice> = Vec::new();
            for value in values {
                if matches!(to_leaf, Leaf::Number { integral: false }) {
                    continue;
                }
                let choice = Choice::Value(value);
                if choice != Choice::Value(to_base.clone()) && !first.contains(&choice) {
                    first.push(choice);
                }
            }
            ladder.retain(|choice| !first.contains(choice));
            first.append(ladder);
            *ladder = first;
            if ladder.is_empty() {
                ladders.remove(to);
            }
        }
    }
}

/// Every string operator comparing one text of the input with another (beyond10x/ess#200):
/// `(fact, op, operand)`, in the order the guards write them.
fn text_operand_comparisons(guards: &[&Predicate]) -> Vec<(FactPath, TextOp, FactPath)> {
    fn walk(predicate: &Predicate, found: &mut Vec<(FactPath, TextOp, FactPath)>) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, found);
                }
            }
            Predicate::Not(inner) => walk(inner, found),
            Predicate::TextMatch {
                path,
                op,
                value: TextOperand::Fact { path: operand, .. },
            } => {
                let triple = (path.clone(), *op, operand.clone());
                if !found.contains(&triple) {
                    found.push(triple);
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for guard in guards {
        walk(guard, &mut found);
    }
    found
}

/// An operand `op` holds of against `text`, and that is not `text` itself
/// (beyond10x/ess#200): `text` without its last character under `starts_with`, without its first
/// under `ends_with`, and without both under `contains` — so an implementation testing the operand
/// against the fact, the wrong way round, refuses it. A text too short to shorten is its own
/// witness; the empty text has none, because every operator holds of it.
pub(crate) fn text_operand_witness(op: TextOp, text: &str) -> Option<String> {
    let characters: Vec<char> = text.chars().collect();
    let kept = match (op, characters.len()) {
        (_, 0) => return None,
        (_, 1) => &characters[..],
        (TextOp::StartsWith, length) => &characters[..length - 1],
        (TextOp::EndsWith, _) => &characters[1..],
        (TextOp::Contains, 2) => &characters[..1],
        (TextOp::Contains, length) => &characters[1..length - 1],
    };
    Some(kept.iter().collect())
}

/// An operand differing from [`text_operand_witness`] at the character `op` decides on, which
/// therefore refutes `op` against `text` (beyond10x/ess#200): the deciding-byte witness a target
/// comparing only lengths, or only a first byte, accepts.
pub(crate) fn text_operand_refutation(op: TextOp, text: &str) -> Option<String> {
    refuting(op, &text_operand_witness(op, text)?)
}

/// For each string operator comparing two texts of the input (beyond10x/ess#200), the operand
/// tried at a text the operator holds of against the fact's base, and at one differing from it at
/// the deciding character; and the fact tried at a text built around the operand's base, which
/// the operator holds of the other way round only. A command with no such comparison keeps its
/// ladders.
fn text_copies(
    builder: &Builder<'_>,
    guards: &[&Predicate],
    ladders: &mut BTreeMap<FactPath, Vec<Choice>>,
) {
    for (fact, op, operand) in text_operand_comparisons(guards) {
        let (
            Some((Leaf::Text, Node::Text(fact_base))),
            Some((Leaf::Text, Node::Text(operand_base))),
        ) = (builder.leaves.get(&fact), builder.leaves.get(&operand))
        else {
            continue;
        };
        let around = match op {
            TextOp::StartsWith => format!("{operand_base}{TEXT_STEP}"),
            TextOp::EndsWith => format!("{TEXT_STEP}{operand_base}"),
            TextOp::Contains => format!("{TEXT_STEP}{operand_base}{TEXT_STEP}"),
        };
        for (to, base, values) in [
            (
                &operand,
                operand_base,
                [
                    text_operand_witness(op, fact_base),
                    text_operand_refutation(op, fact_base),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>(),
            ),
            (&fact, fact_base, vec![around]),
        ] {
            let ladder = ladders.entry(to.clone()).or_default();
            for value in values {
                let choice = Choice::Value(Node::Text(value));
                if choice != Choice::Value(Node::Text(base.clone())) && !ladder.contains(&choice) {
                    ladder.push(choice);
                }
            }
            if ladder.is_empty() {
                ladders.remove(to);
            }
        }
    }
}

/// The farthest position a text is composed to hold a value at, exclusive ([`part_texts`]).
const MAX_PART_POSITION: u64 = 64;

/// What one part of a text is compared with ([`part_comparisons`]): a literal, or another fact.
#[derive(Debug, Clone, PartialEq)]
enum PartOf {
    Literal(String),
    Fact(FactPath),
}

/// One comparison of `split_part(<text>, <separator>, <position>)` with a text
/// (`docs/design/text-split-part.md`): the text it cuts, how, and what the part is compared with.
#[derive(Debug, Clone, PartialEq)]
struct PartComparison {
    text: FactPath,
    separator: String,
    position: i64,
    other: PartOf,
}

/// Every comparison of one part of a text the guards make, in the order they write them. Only a
/// part of a text read directly: a part of a part has no composition here, and the ladders alone
/// look for its witness.
fn part_comparisons(guards: &[&Predicate]) -> Vec<PartComparison> {
    fn walk(predicate: &Predicate, found: &mut Vec<PartComparison>) {
        match predicate {
            Predicate::All(children) | Predicate::Any(children) => {
                for child in children {
                    walk(child, found);
                }
            }
            Predicate::Not(inner) => walk(inner, found),
            Predicate::Compare { left, right, .. } => {
                for (part, other) in [(left, right), (right, left)] {
                    let Operand::Derived(ess_primitives::predicate::Derived::Call(expr)) = part
                    else {
                        continue;
                    };
                    let Some((ess_primitives::expr::Expr::Read { path, .. }, separator, position)) =
                        expr.split_part()
                    else {
                        continue;
                    };
                    let other = match other {
                        Operand::Literal(FactValue::Text(text)) => PartOf::Literal(text.clone()),
                        Operand::Fact(path) => PartOf::Fact(path.clone()),
                        _ => continue,
                    };
                    let comparison = PartComparison {
                        text: path.clone(),
                        separator: separator.to_owned(),
                        position,
                        other,
                    };
                    if !found.contains(&comparison) {
                        found.push(comparison);
                    }
                }
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for guard in guards {
        walk(guard, &mut found);
    }
    found
}

/// A text of `|position| + 1` parts, each `filler` but the one at `position` (counted as
/// `split_part` counts, from `1` at the front and `-1` at the back), which is `held`, joined by
/// `separator`: `held:filler` at `1`, `filler:held` at `-1`. One part more than the position
/// needs, so a target reading the whole text, or the part at the other end, reads another value.
fn holding_part(separator: &str, position: i64, held: &str, filler: &str) -> String {
    let reach =
        usize::try_from(position.unsigned_abs()).expect("a position under MAX_PART_POSITION");
    let count = reach + 1;
    // From the front, part `reach` is index `reach - 1`; from the back, of `reach + 1` parts, it is
    // index `1`.
    let at = if position > 0 { reach - 1 } else { 1 };
    let mut parts = vec![filler; count];
    parts[at] = held;
    parts.join(separator)
}

/// The text a comparison of one of its parts is decided at, and the text that holds the compared
/// value at a neighbouring position only ([`part_comparisons`]). `None` where the compared value or
/// the filler cannot stand as one part: it holds the separator, either is empty, or they are one
/// text.
fn part_texts(comparison: &PartComparison, held: &str, filler: &str) -> Option<(String, String)> {
    let separator = comparison.separator.as_str();
    let position = comparison.position;
    // A position is a literal of the model; a text of more parts than this is no witness worth
    // composing, and the ladders alone look for one.
    if held.contains(separator)
        || filler.contains(separator)
        || held.is_empty()
        || filler.is_empty()
        || filler == held
        || position.unsigned_abs() >= MAX_PART_POSITION
    {
        return None;
    }
    let beside = if position > 0 {
        position + 1
    } else {
        position - 1
    };
    Some((
        holding_part(separator, position, held, filler),
        holding_part(separator, beside, held, filler),
    ))
}

/// What one comparison of a part composes its text from ([`part_comparisons`]): the text's base,
/// the value its part is to hold, and the value of every other part. A literal or another text of
/// the input is held at the position, the text's own base around it. A part compared with its own
/// text (`split_part(id, ":", 1) != id`) is decided by whether the text holds the separator at
/// all: the base is held at the position and the leaf's next instance's witness around it, so the
/// two parts differ. `None` where the text or the other side is no text leaf of the input.
fn part_values(
    builder: &Builder<'_>,
    comparison: &PartComparison,
) -> Option<(String, String, String)> {
    let Some((Leaf::Text, Node::Text(base))) = builder.leaves.get(&comparison.text) else {
        return None;
    };
    let separator = comparison.separator.as_str();
    let own = base.replace(separator, "");
    match &comparison.other {
        PartOf::Literal(text) => Some((base.clone(), text.clone(), own)),
        PartOf::Fact(path) if *path == comparison.text => {
            let next = Distinction::further(builder.distinction.get() + 1);
            let Node::Text(next) = primitive_value(Primitive::String, path, next) else {
                return None;
            };
            Some((base.clone(), own, next.replace(separator, "")))
        }
        PartOf::Fact(path) => match builder.leaves.get(path) {
            Some((Leaf::Text, Node::Text(other))) => Some((base.clone(), other.clone(), own)),
            _ => None,
        },
    }
}

/// For each comparison of one part of a text of the input with a literal, another text of the
/// input or the text itself (`docs/design/text-split-part.md`), the text tried at a text holding
/// that value at the position and another value as every further part ([`part_values`]), which
/// decides the comparison as equal while the whole text and the part at the other end differ; and
/// another text compared tried at the part the text's base holds. The decoy holding the value at
/// another position is the refutation tried first ([`part_refutations_at`]). A command with no
/// such comparison keeps its ladders.
fn part_copies(
    builder: &Builder<'_>,
    guards: &[&Predicate],
    ladders: &mut BTreeMap<FactPath, Vec<Choice>>,
) {
    for comparison in part_comparisons(guards) {
        let Some((base, held, filler)) = part_values(builder, &comparison) else {
            continue;
        };
        let mut tried: Vec<(&FactPath, String)> = Vec::new();
        if let Some((holding, _)) = part_texts(&comparison, &held, &filler) {
            tried.push((&comparison.text, holding));
        }
        match &comparison.other {
            PartOf::Fact(other) if *other != comparison.text => {
                if let Some(part) = ess_primitives::expr::text_part(
                    &base,
                    &comparison.separator,
                    comparison.position,
                ) {
                    tried.push((other, part.to_owned()));
                }
            }
            PartOf::Fact(_) | PartOf::Literal(_) => {}
        }
        for (to, value) in tried {
            let Some((_, at_base)) = builder.leaves.get(to) else {
                continue;
            };
            let ladder = ladders.entry(to.clone()).or_default();
            let choice = Choice::Value(Node::Text(value));
            if Choice::Value(at_base.clone()) != choice && !ladder.contains(&choice) {
                ladder.push(choice);
            }
            if ladder.is_empty() {
                ladders.remove(to);
            }
        }
    }
}

/// Per comparison of one part of a text of the input with another value ([`part_comparisons`]),
/// the text holding the compared value at a neighbouring position only, every other leaf at its
/// base: the input the refusing side is sent first, on which a target reading the wrong part
/// decides the other way. A part compared with its own text has none: its refusing side is a
/// text without the separator, the base.
fn part_refutations_at(builder: &Builder<'_>, guards: &[&Predicate]) -> Vec<(FactPath, String)> {
    let mut found = Vec::new();
    for comparison in part_comparisons(guards) {
        if comparison.other == PartOf::Fact(comparison.text.clone()) {
            continue;
        }
        let Some((_, held, filler)) = part_values(builder, &comparison) else {
            continue;
        };
        if let Some((_, beside)) = part_texts(&comparison, &held, &filler) {
            let refutation = (comparison.text.clone(), beside);
            if !found.contains(&refutation) {
                found.push(refutation);
            }
        }
    }
    found
}

/// The refuting inputs tried first: each case-insensitive guard's literal with one character
/// changed ([`fold_refutations_at`]), each string operator against another input refuted by its
/// operand changed at the deciding character (beyond10x/ess#200,
/// [`text_operand_refutations_at`]), and each part of a text compared with a value held at another
/// position ([`part_refutations_at`]).
fn refutations_at(builder: &Builder<'_>, guards: &[&Predicate]) -> Vec<(FactPath, String)> {
    let mut found = fold_refutations_at(guards);
    found.extend(text_operand_refutations_at(builder, guards));
    found.extend(part_refutations_at(builder, guards));
    found
}

/// Per string operator comparing two texts of the input, the operand at the deciding-character
/// refutation of the fact's base ([`text_operand_refutation`]): the input a refuting branch is
/// sent first (beyond10x/ess#200), as a case-insensitive guard's is.
fn text_operand_refutations_at(
    builder: &Builder<'_>,
    guards: &[&Predicate],
) -> Vec<(FactPath, String)> {
    let mut found = Vec::new();
    for (fact, op, operand) in text_operand_comparisons(guards) {
        if let (Some((Leaf::Text, Node::Text(fact_base))), Some((Leaf::Text, _))) =
            (builder.leaves.get(&fact), builder.leaves.get(&operand))
        {
            if let Some(text) = text_operand_refutation(op, fact_base) {
                if !found.contains(&(operand.clone(), text.clone())) {
                    found.push((operand, text));
                }
            }
        }
    }
    found
}

/// One entity invariant a branch holds its input to ([`outcome_constraints`]).
#[derive(Debug, Clone, PartialEq)]
struct Held {
    /// The invariant with every read moved to the input path the branch copies into it.
    predicate: Predicate,
    /// The entity that declares it.
    entity: String,
    /// The invariant as the author wrote it.
    statement: String,
}

impl Held {
    /// How a refusal names it.
    fn describe(&self) -> String {
        format!("`{}` invariant `{}`", self.entity, self.statement)
    }
}

/// The entity invariants every branch of `command` holds its input to, by the branch's index, each
/// read moved from the stored field to the input path the branch copies into it
/// (beyond10x/ess#234).
///
/// `sets: {fingerprint: input.fingerprint}` beside `fingerprint.version == "canonical-v1"` reads
/// `fingerprint.version == "canonical-v1"` of the input. Only an invariant every read of which lands
/// on a copied input is one: a read of a field the branch leaves alone, sets from a literal or
/// generates is not the input's to satisfy, and the invariant is left out rather than half-read.
fn outcome_constraints(ir: &EssIr, command: &ResolvedCommand) -> Vec<Vec<Held>> {
    use ess_compiler::ir::{ResolvedPayloadField, ResolvedPayloadValue};
    fn copies(
        fields: &[ResolvedPayloadField],
        at: Option<&FactPath>,
        found: &mut Vec<(FactPath, FactPath)>,
    ) {
        for field in fields {
            let Ok(target) = FactPath::new(&field.target) else {
                continue;
            };
            let stored = at.map_or_else(|| target.clone(), |at| joined(at, &target));
            match &field.value {
                ResolvedPayloadValue::InputField { field, .. }
                | ResolvedPayloadValue::InputOrGenerated { field, .. } => {
                    if let Ok(input) = FactPath::new(field) {
                        found.push((stored, input));
                    }
                }
                ResolvedPayloadValue::Struct { fields } => copies(fields, Some(&stored), found),
                _ => {}
            }
        }
    }
    let mut constraints = Vec::new();
    for outcome in &command.outcomes {
        let mut held: Vec<Held> = Vec::new();
        let mut written: Vec<(&ess_compiler::ir::EntityHandle, &[ResolvedPayloadField])> =
            Vec::new();
        if let Some(subject) = &outcome.subject {
            written.push((&subject.entity, &outcome.sets));
        }
        for affect in &outcome.affects {
            written.push((&affect.entity, &affect.sets));
        }
        for (entity, sets) in written {
            let mut copied = Vec::new();
            copies(sets, None, &mut copied);
            if copied.is_empty() {
                continue;
            }
            let declared = ir.entity(entity);
            for invariant in &declared.invariants {
                let unmapped = std::cell::Cell::new(false);
                let moved = remapped(
                    &invariant.predicate,
                    &|read: &FactPath| {
                        let found = copied.iter().find_map(|(stored, input)| {
                            read.segments().strip_prefix(stored.segments()).map(|rest| {
                                if rest.is_empty() {
                                    input.clone()
                                } else {
                                    joined(input, &FactPath::from_segments(rest))
                                }
                            })
                        });
                        if found.is_none() {
                            unmapped.set(true);
                        }
                        found
                    },
                    &[],
                );
                if !unmapped.get() && !held.iter().any(|known| known.predicate == moved) {
                    held.push(Held {
                        predicate: moved,
                        entity: declared.name.to_string(),
                        statement: invariant.statement.clone(),
                    });
                }
            }
        }
        constraints.push(held);
    }
    constraints
}

/// Every invariant [`outcome_constraints`] holds any branch to, once, in branch order.
fn entity_constraints(constrained: &[Vec<Held>]) -> Vec<Predicate> {
    let mut all: Vec<Predicate> = Vec::new();
    for held in constrained.iter().flatten() {
        if !all.contains(&held.predicate) {
            all.push(held.predicate.clone());
        }
    }
    all
}

/// The part of `outcome`'s condition that reads the input alone, where it has one.
fn input_guard(outcome: &ess_compiler::ir::ResolvedOutcome) -> Option<&Predicate> {
    use ess_compiler::ir::ResolvedCondition;
    match &outcome.condition {
        ResolvedCondition::When { predicate }
        | ResolvedCondition::ExternalWhen { predicate, .. } => Some(predicate),
        ResolvedCondition::SubjectField { predicate, .. }
        | ResolvedCondition::SubjectState { predicate, .. }
        | ResolvedCondition::StateChange { predicate, .. } => predicate.as_ref(),
        ResolvedCondition::SubjectPredicate { input, .. }
        | ResolvedCondition::ExternalSubject { input, .. }
        | ResolvedCondition::Related { input, .. } => input.as_ref(),
        _ => None,
    }
}

/// The branches of `command`, by index, that can answer an input with these facts, whatever row
/// or provider the scenario arranges: every branch whose input guard the facts do not refute, up
/// to and including the first accepting `when:` they satisfy, and none where an input-guarded
/// refusal they satisfy answers first. Over-approximate on purpose: a branch left in costs a
/// candidate, a branch left out could send an input that branch's entity refuses.
fn reachable(command: &ResolvedCommand, facts: &crate::InputFacts<'_>) -> Vec<usize> {
    use ess_compiler::ir::ResolvedCondition;
    let refused = command.outcomes.iter().any(|outcome| {
        outcome.error.is_some()
            && matches!(&outcome.condition, ResolvedCondition::When { predicate }
                if matches!(facts.decide(predicate), Decision::Satisfied))
    });
    if refused {
        return Vec::new();
    }
    let mut reached = Vec::new();
    for (index, outcome) in command.outcomes.iter().enumerate() {
        let decided = input_guard(outcome).map(|guard| facts.decide(guard));
        if matches!(decided, Some(Decision::Refuted(_))) {
            continue;
        }
        reached.push(index);
        if outcome.error.is_none()
            && matches!(outcome.condition, ResolvedCondition::When { .. })
            && matches!(decided, Some(Decision::Satisfied))
        {
            break;
        }
    }
    reached
}

/// A stored row beside an input, read by a `when_subject:` guard: `input.x` is the input's `x`,
/// every other path is a stored field of the row.
struct HeldRow<'a, 'ir> {
    input: &'a crate::InputFacts<'ir>,
    stored: ess_primitives::facts::FactStore,
}

impl HeldRow<'_, '_> {
    /// The input path a read names, where it names one.
    fn input_path(path: &FactPath) -> Option<FactPath> {
        match path.segments().split_first() {
            Some((head, rest)) if head == "input" && !rest.is_empty() => {
                Some(FactPath::from_segments(rest))
            }
            _ => None,
        }
    }
}

impl ess_primitives::facts::FactSource for HeldRow<'_, '_> {
    fn fact(&self, path: &FactPath) -> Option<FactValue> {
        match Self::input_path(path) {
            Some(input) => ess_primitives::facts::FactSource::fact(self.input, &input),
            None => self.stored.fact(path),
        }
    }

    fn present(&self, path: &FactPath) -> bool {
        match Self::input_path(path) {
            Some(input) => ess_primitives::facts::FactSource::present(self.input, &input),
            None => self.stored.present(path),
        }
    }

    fn scales(&self) -> &ess_primitives::facts::Scales {
        ess_primitives::facts::FactSource::scales(self.input)
    }

    fn orders_as_instant(&self, path: &FactPath) -> bool {
        Self::input_path(path).is_some_and(|input| {
            ess_primitives::facts::FactSource::orders_as_instant(self.input, &input)
        })
    }

    fn now(&self) -> Option<Rfc3339Instant> {
        ess_primitives::facts::FactSource::now(self.input)
    }
}

/// How many stored rows [`held_rows_answer`] tries at most.
const MAX_HELD_ROWS: usize = 256;

/// How the rows of a stored field are tried, by the type the entity declares for it.
enum HeldKind {
    /// An `Integer`: one either side.
    Integer,
    /// A `Decimal`, which declares no scale: a tenth of the finest unit any literal it is compared
    /// with writes, so a row between two whole numbers is tried.
    Decimal,
    /// A `String`: the texts it is compared with, and one that is none of them.
    Text,
    /// An enum: its variants, bounded.
    Enum(Vec<String>),
}

/// The kind of the stored field at `path` of `entity`, or `None` where the walk has no ladder for
/// its type.
fn held_kind(ir: &EssIr, entity: &EntityHandle, path: &FactPath) -> Option<HeldKind> {
    let declared = ir.entity(entity);
    let fields: Vec<_> = std::iter::once(declared.identity.clone())
        .chain(declared.fields.iter().cloned())
        .collect();
    let resolved = ess_compiler::expression::resolve_path(ir, &fields, path, "held rows").ok()?;
    if let Some(variants) = resolved.variants {
        return Some(HeldKind::Enum(variants));
    }
    match resolved.terminal {
        ResolvedTypeRef::Primitive {
            name: Primitive::Integer,
        } => Some(HeldKind::Integer),
        ResolvedTypeRef::Primitive {
            name: Primitive::Decimal,
        } => Some(HeldKind::Decimal),
        ResolvedTypeRef::Primitive {
            name: Primitive::String,
        } => Some(HeldKind::Text),
        _ => None,
    }
}

/// The fractional digits `number` is written with.
fn fraction_digits(number: Number) -> usize {
    number
        .exact_text()
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len())
}

/// `value` moved by `step`, rounded to the digits `step` carries.
fn moved(value: f64, step: f64, digits: usize) -> Option<FactValue> {
    let text = format!("{:.*}", digits, value + step);
    FactValue::number(text.parse::<f64>().ok()?).ok()
}

/// The values a stored field of this kind takes: the literals the invariants and the guard compare
/// it with and the values the input sends the guard, one step either side for a number.
fn held_rungs(
    kind: &HeldKind,
    literals: &[FactValue],
    sent: &[FactValue],
) -> Option<Vec<FactValue>> {
    let mut rungs: Vec<FactValue> = Vec::new();
    let mut add = |value: FactValue| {
        if !rungs.contains(&value) {
            rungs.push(value);
        }
    };
    match kind {
        HeldKind::Integer | HeldKind::Decimal => {
            let numbers: Vec<Number> = literals
                .iter()
                .chain(sent)
                .filter_map(FactValue::as_number)
                .collect();
            if numbers.is_empty() {
                return None;
            }
            let digits = numbers.iter().copied().map(fraction_digits).max()?;
            let (step, digits) = match kind {
                HeldKind::Decimal => (10f64.powi(-i32::try_from(digits + 1).ok()?), digits + 1),
                _ => (1.0, 0),
            };
            for number in numbers {
                let value = number.get();
                add(moved(value, -step, digits)?);
                add(moved(value, 0.0, digits)?);
                add(moved(value, step, digits)?);
            }
        }
        HeldKind::Text | HeldKind::Enum(_) => {
            let texts: Vec<&str> = literals
                .iter()
                .chain(sent)
                .filter_map(FactValue::as_text)
                .collect();
            for text in &texts {
                add(FactValue::text(*text));
            }
            if let HeldKind::Enum(variants) = kind {
                for variant in variants.iter().take(8) {
                    add(FactValue::text(variant.clone()));
                }
            } else {
                let mut other = String::from("other");
                while texts.contains(&other.as_str()) {
                    other.push('_');
                }
                add(FactValue::text(other));
            }
        }
    }
    Some(rungs)
}

/// Whether `guard`, a `when_subject:` predicate over the stored fields and the input, holds of
/// every row `entity`'s invariants admit: `Some(true)` where it does, `Some(false)` where an
/// admitted row refutes it, `None` where it cannot be decided.
///
/// The rows tried are the bounded walk's own. Each stored field the guard reads takes the literals
/// the entity's invariants and the guard compare it with and the values the input sends the guard,
/// one step either side for a number ([`held_rungs`], by the field's declared type), and a row any
/// invariant refutes is left out. `value >= input.value` beside `value >= 1` holds of every row for
/// an input of 0 (stored `value` at its bound already satisfies it) and not for an input of 5 (the
/// row at the bound does not). A field whose type has no ladder, or more rows than
/// [`MAX_HELD_ROWS`], leaves the guard undecided.
fn held_rows_answer(
    ir: &EssIr,
    entity: &EntityHandle,
    guard: &Predicate,
    facts: &crate::InputFacts<'_>,
) -> Option<bool> {
    use ess_primitives::facts::{FactSource, FactStore};
    use ess_primitives::predicate::Truth;
    let invariants: Vec<&Predicate> = ir
        .entity(entity)
        .invariants
        .iter()
        .map(|invariant| &invariant.predicate)
        .collect();
    let mut stored: Vec<FactPath> = Vec::new();
    let mut sent: Vec<FactValue> = Vec::new();
    for read in guard.fact_paths() {
        if let Some(input) = HeldRow::input_path(read) {
            sent.extend(facts.fact(&input));
        } else if !stored.contains(read) {
            stored.push(read.clone());
        }
    }
    let mut ladders: Vec<Vec<FactValue>> = Vec::new();
    for path in &stored {
        let kind = held_kind(ir, entity, path)?;
        let mut literals = literals_at(&invariants, path);
        literals.extend(literals_at(&[guard], path));
        ladders.push(held_rungs(&kind, &literals, &sent)?);
    }
    let mut rows: Vec<Vec<FactValue>> = vec![Vec::new()];
    for ladder in &ladders {
        rows = rows
            .into_iter()
            .flat_map(|row| {
                ladder.iter().map(move |rung| {
                    let mut next = row.clone();
                    next.push(rung.clone());
                    next
                })
            })
            .collect();
        if rows.len() > MAX_HELD_ROWS {
            return None;
        }
    }
    let (mut refuted, mut unknown, mut admitted) = (false, false, false);
    for row in rows {
        let mut store = FactStore::new();
        for (path, value) in stored.iter().zip(row) {
            store.set(path.clone(), value);
        }
        let held = HeldRow {
            input: facts,
            stored: store,
        };
        if invariants
            .iter()
            .any(|invariant| invariant.evaluate(&held) == Truth::False)
        {
            continue;
        }
        admitted = true;
        match guard.evaluate(&held) {
            Truth::True => {}
            Truth::False => refuted = true,
            Truth::Unknown => unknown = true,
        }
    }
    if !admitted || (unknown && !refuted) {
        return None;
    }
    Some(!refuted)
}

/// Whether the model answers `facts` with a refusal selected by the held state, whatever state the
/// row `outcome` updates or moves rests in: for each state the branch can be taken from, a refusal
/// the precedence plan reads before `outcome`, whose `when_subject_state:` (or
/// `when_state_changes:`) admits that state and whose input guard, where it has one, the input
/// meets; or a `when_subject:` refusal every row the entity's invariants admit meets
/// ([`held_rows_answer`]). A branch that creates its row has no held state to answer at.
fn answered_by_held_refusal(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ess_compiler::ir::ResolvedOutcome,
    entity: &EntityHandle,
    facts: &crate::InputFacts<'_>,
) -> bool {
    use ess_compiler::ir::{ResolvedCondition, ResolvedEffect};
    let Some(subject) = &outcome.subject else {
        return false;
    };
    if matches!(subject.effect, ResolvedEffect::Creates) {
        return false;
    }
    let before = crate::synthesize::precedence::answers_before(ir.format(), command, outcome);
    let mut starts = ir
        .entity(entity)
        .lifecycle
        .states
        .iter()
        .filter(|state| {
            crate::synthesize::admits_held_state(&outcome.condition, state)
                && subject
                    .effect
                    .transition()
                    .is_none_or(|transition| transition.from.contains(state))
        })
        .peekable();
    starts.peek().is_some()
        && starts.all(|state| {
            before.iter().any(|branch| {
                let met = |guard: &Predicate| matches!(facts.decide(guard), Decision::Satisfied);
                branch.error.is_some()
                    && crate::synthesize::admits_held_state(&branch.condition, state)
                    && match &branch.condition {
                        ResolvedCondition::SubjectState { predicate, .. }
                        | ResolvedCondition::StateChange { predicate, .. } => {
                            predicate.as_ref().is_none_or(met)
                        }
                        // A stored-field guard answers the input where every row the entity's
                        // invariants admit meets it; one it cannot decide is not reported
                        // against, as everywhere in this walk.
                        ResolvedCondition::SubjectPredicate { predicate, input } => {
                            input.as_ref().is_none_or(met)
                                && held_rows_answer(ir, entity, predicate, facts) != Some(false)
                        }
                        _ => false,
                    }
            })
        })
}

/// The first entity invariant of a branch `input` can reach that `input` refutes, or `None`. An
/// input that does not flatten is [`admitted_inputs`]'s to refuse.
fn broken<'h>(
    ir: &EssIr,
    command: &ResolvedCommand,
    constrained: &'h [Vec<Held>],
    input: &BTreeMap<String, Node>,
) -> Option<&'h Held> {
    let facts = crate::input::flatten(ir, command, input).ok()?;
    reachable(command, &facts).into_iter().find_map(|index| {
        constrained[index]
            .iter()
            .find(|held| matches!(facts.decide(&held.predicate), Decision::Refuted(_)))
    })
}

/// The value `input` holds at `path`, reading a list's element by its position.
fn node_at<'n>(input: &'n BTreeMap<String, Node>, path: &FactPath) -> Option<&'n Node> {
    let (first, rest) = path.segments().split_first()?;
    let mut node = input.get(first)?;
    for segment in rest {
        node = match node {
            Node::Map(members) => members.get(segment)?,
            Node::Seq(items) => items.get(segment.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(node)
}

/// `inputs`, each held to the entity invariants of every branch it can reach ([`reachable`],
/// beyond10x/ess#234).
///
/// A guard's ladder moves one leaf, and an invariant may tie it to another (`origin == route`
/// beside `origin == "eu"`, `low < high` beside `low > 10`); two branches may copy one input into
/// two entities whose invariants disagree. A candidate that breaks an invariant of a branch it can
/// reach is solved again for those invariants with every leaf it moved off the base kept where it
/// is ([`resolved`]), so the partner follows; where that finds nothing it is dropped, never sent.
/// A command no branch of which copies its input into an entity with such an invariant keeps its
/// candidates unchanged.
fn within_invariants(
    builder: &mut Builder<'_>,
    command: &ResolvedCommand,
    constrained: &[Vec<Held>],
    inputs: Vec<BTreeMap<String, Node>>,
) -> Result<Vec<BTreeMap<String, Node>>, WitnessGap> {
    if constrained.iter().all(Vec::is_empty) {
        return Ok(inputs);
    }
    let ir = builder.ir;
    let mut kept: Vec<BTreeMap<String, Node>> = Vec::new();
    for input in inputs {
        let input = if broken(ir, command, constrained, &input).is_none() {
            input
        } else {
            match resolved(builder, command, constrained, &input)? {
                Some(solved)
                    if broken(ir, command, constrained, &solved).is_none()
                        && !admitted_inputs(ir, command, vec![solved.clone()]).is_empty() =>
                {
                    solved
                }
                _ => continue,
            }
        };
        if !kept.contains(&input) {
            kept.push(input);
        }
    }
    Ok(kept)
}

/// `input` solved again for the invariants of the structs it holds and of every branch it can
/// reach, with each leaf it holds off the base pinned where it is: `None` where it holds a shape
/// only a guard's choice builds (a length, an omission), or no bounded candidate satisfies them.
/// The base itself is solved too: [`repair`] may have met only the struct invariants, where the
/// branches' entities disagree. The builder's base is left as it was.
fn resolved(
    builder: &mut Builder<'_>,
    command: &ResolvedCommand,
    constrained: &[Vec<Held>],
    input: &BTreeMap<String, Node>,
) -> Result<Option<BTreeMap<String, Node>>, WitnessGap> {
    let Ok(facts) = crate::input::flatten(builder.ir, command, input) else {
        return Ok(None);
    };
    let mut owed = builder.struct_invariants.clone();
    for index in reachable(command, &facts) {
        for held in &constrained[index] {
            if !owed.contains(&held.predicate) {
                owed.push(held.predicate.clone());
            }
        }
    }
    let pins: BTreeMap<FactPath, Choice> = builder
        .leaves
        .iter()
        .filter_map(|(path, (_, base))| {
            node_at(input, path)
                .filter(|held| *held != base)
                .map(|held| (path.clone(), Choice::Value(held.clone())))
        })
        .collect();
    let frozen: BTreeSet<FactPath> = pins.keys().cloned().collect();
    let saved = builder.fixed.clone();
    let unrepaired = builder.unrepaired.clone();
    builder.fixed.extend(pins);
    let rebuilt = builder.input(command, &BTreeMap::new())?;
    let found = if rebuilt == *input {
        match solve(builder, command, &owed.iter().collect::<Vec<_>>(), &frozen)?.0 {
            Some(overrides) => Some(builder.input(command, &overrides)?),
            None => None,
        }
    } else {
        None
    };
    builder.fixed = saved;
    builder.unrepaired = unrepaired;
    builder.input(command, &BTreeMap::new())?;
    Ok(found)
}

/// [`solve`], and where it finds nothing and the invariants count a list no guard expanded
/// (`parts.count == 2`), again on a builder that expands it — which becomes `builder` where it
/// finds a solution, so the list's length is a choice the base can carry. Also answers how many
/// candidates were tried.
fn widened_solve(
    builder: &mut Builder<'_>,
    command: &ResolvedCommand,
    constraints: &[Predicate],
) -> Result<(Option<BTreeMap<FactPath, Choice>>, usize), WitnessGap> {
    let refs: Vec<&Predicate> = constraints.iter().collect();
    let (found, tried) = solve(builder, command, &refs, &BTreeSet::new())?;
    if found.is_some() {
        return Ok((found, tried));
    }
    let lists = list_reads(&refs);
    if lists.is_subset(&builder.expand) {
        return Ok((None, tried));
    }
    let mut expand = builder.expand.clone();
    expand.extend(lists);
    let mut wider = Builder::new(
        builder.ir,
        builder.distinction,
        expand,
        builder.positional.clone(),
    )
    .reading(builder.read.clone());
    // What the base already holds in place of its own witness (`ground_invariants`) holds on
    // the wider builder too.
    wider.fixed = builder.fixed.clone();
    wider.input(command, &BTreeMap::new())?;
    let (found, more) = solve(&mut wider, command, &refs, &BTreeSet::new())?;
    if found.is_some() {
        *builder = wider;
    }
    Ok((found, tried + more))
}

/// Solves the base witness for the invariants over the input: those of every struct it holds, and
/// those of every entity a branch copies it into ([`outcome_constraints`]) — beyond10x/ess#234.
///
/// Rule 2's base is a value of each leaf's own type, and a struct's or an entity's invariant over
/// two leaves (`zone == "utc"`, `origin == route`, `low < high`) is refused by it: every candidate
/// built on it is dropped by [`admitted_inputs`], or creates a row the model's own invariant
/// refuses. Where the base already satisfies them, or no invariant reads the input, nothing moves
/// and every suite keeps its bytes. Otherwise the leaves the invariants read are tried at the
/// invariants' own literals, one either side, and at each other's base for an equality, in the
/// bounded order rule 4 walks; the first candidate the invariants and the declared types admit
/// becomes the base of every candidate. A leaf a guard reads is still varied from there.
///
/// Where the bounded search satisfies the struct invariants but not every branch's entity
/// invariants together — two branches may copy one input into entities that disagree — the struct
/// invariants alone are solved for, and [`within_invariants`] solves each candidate for the
/// branches it reaches. A candidate reaching a branch whose invariants nothing satisfies is
/// dropped, and synthesis refuses that branch naming them ([`unmet_invariants`]).
fn repair(
    builder: &mut Builder<'_>,
    command: &ResolvedCommand,
    constrained: &[Vec<Held>],
) -> Result<(), WitnessGap> {
    let structs = builder.struct_invariants.clone();
    let mut all = structs.clone();
    for constraint in entity_constraints(constrained) {
        if !all.contains(&constraint) {
            all.push(constraint);
        }
    }
    for constraints in [all, structs] {
        if constraints.is_empty() {
            return Ok(());
        }
        if let (Some(fixed), _) = widened_solve(builder, command, &constraints)? {
            if !fixed.is_empty() {
                builder.fixed.extend(fixed);
                // Recorded again, so every ladder is built from the repaired base.
                builder.input(command, &BTreeMap::new())?;
            }
            return Ok(());
        }
    }
    Ok(())
}

/// The entity invariants `outcome` holds the input of `command` to that no bounded candidate
/// satisfies together with the invariants of the structs the input holds, named, with how many
/// candidates were tried; `None` where they are met, or `outcome` copies no input into an entity
/// with an invariant over it (beyond10x/ess#234).
///
/// Every candidate reaching such a branch is dropped ([`within_invariants`]), so the branch has
/// no input to send; this names why, so synthesis refuses it rather than reporting a guard.
///
/// With `guarded`, the branch's own input guard is solved for as well, and the invariants are
/// named only where the guard alone is met and the guard with them is not: a guard that
/// contradicts the entity it creates (`weight < 0` beside `weight >= 0`) sends nothing either.
///
/// # Errors
///
/// [`WitnessGap`] when some field of the input has no safe value at all.
pub(crate) fn unmet_invariants(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ess_compiler::ir::ResolvedOutcome,
    guarded: bool,
) -> Result<Option<(String, usize)>, WitnessGap> {
    let Some(index) = command
        .outcomes
        .iter()
        .position(|branch| branch.name == outcome.name)
    else {
        return Ok(None);
    };
    let constrained = outcome_constraints(ir, command);
    let owed = &constrained[index];
    if owed.is_empty() {
        return Ok(None);
    }
    let solves = |extra: &[Predicate]| -> Result<(bool, usize), WitnessGap> {
        let mut builder = Builder::new(ir, Distinction::PLAIN, BTreeSet::new(), BTreeMap::new());
        builder.input(command, &BTreeMap::new())?;
        let mut constraints = builder.struct_invariants.clone();
        for predicate in extra {
            if !constraints.contains(predicate) {
                constraints.push(predicate.clone());
            }
        }
        let (found, tried) = widened_solve(&mut builder, command, &constraints)?;
        Ok((found.is_some(), tried))
    };
    let mut named: Vec<String> = owed.iter().map(Held::describe).collect();
    let mut invariants: Vec<Predicate> = owed.iter().map(|held| held.predicate.clone()).collect();
    if guarded {
        let Some(guard) = input_guard(outcome) else {
            return Ok(None);
        };
        if !solves(std::slice::from_ref(guard))?.0 {
            return Ok(None);
        }
        invariants.push(guard.clone());
        named.push(format!("the branch's guard `{guard}`"));
    }
    let (found, tried) = solves(&invariants)?;
    Ok((!found).then(|| (named.join(" and "), tried)))
}

/// The first entity invariant of `outcome` that `input` refutes, named ([`Held::describe`]), or
/// `None` (beyond10x/ess#234): the last check before an input is sent for a branch that copies it
/// into an entity.
pub(crate) fn invariant_broken_by(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ess_compiler::ir::ResolvedOutcome,
    input: &BTreeMap<String, Node>,
) -> Option<String> {
    let index = command
        .outcomes
        .iter()
        .position(|branch| branch.name == outcome.name)?;
    let constrained = outcome_constraints(ir, command);
    let owed = &constrained[index];
    if owed.is_empty() {
        return None;
    }
    let facts = crate::input::flatten(ir, command, input).ok()?;
    owed.iter()
        .find(|held| matches!(facts.decide(&held.predicate), Decision::Refuted(_)))
        .map(Held::describe)
}

/// An input `outcome` answers that leaves its entity breaking an invariant the model declares no
/// outcome for (beyond10x/ess#738): [`candidates`]' walk over the invariants the branch holds its
/// input to, kept where [`within_invariants`] would drop them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Outside {
    /// The invariant as the author wrote it.
    pub(crate) statement: String,
    /// The input the invariant reads, by path, as sent.
    pub(crate) input: Vec<(String, Node)>,
}

/// The first input of the bounded walk that `outcome` answers and that refutes an invariant of
/// `entity`, or `None` (beyond10x/ess#738).
///
/// An invariant is one the branch holds its input to ([`outcome_constraints`]): every read lands on
/// an input the branch copies into the entity. The walk is [`candidates`]' with the invariants as
/// its guards beside the branch's own input guard, and [`Admission::Raw`], so the inputs the
/// invariants exclude are not dropped. An input counts where the branch's input guard is decided
/// satisfied, no input-guarded refusal answers it first ([`reachable`]), every field's declared
/// type admits it and some invariant is refuted. One neighbour per comparison, as everywhere in
/// this module: no invariant solver, so a hole the walk does not reach is not reported.
///
/// # Errors
///
/// [`WitnessGap`] when some field of the input has no safe value at all.
pub(crate) fn outside_invariant(
    ir: &EssIr,
    command: &ResolvedCommand,
    outcome: &ess_compiler::ir::ResolvedOutcome,
    entity: &EntityHandle,
) -> Result<Option<Outside>, WitnessGap> {
    let Some(index) = command
        .outcomes
        .iter()
        .position(|branch| branch.name == outcome.name)
    else {
        return Ok(None);
    };
    let declared = ir.entity(entity).name.to_string();
    let constrained = outcome_constraints(ir, command);
    let owed: Vec<&Held> = constrained[index]
        .iter()
        .filter(|held| held.entity == declared)
        .collect();
    if owed.is_empty() {
        return Ok(None);
    }
    let guard = input_guard(outcome);
    let mut guards: Vec<&Predicate> = owed.iter().map(|held| &held.predicate).collect();
    guards.extend(guard);
    let (inputs, _, _) = search_with(
        ir,
        command,
        &guards,
        Distinction::PLAIN,
        false,
        Goals::Every,
        Admission::Raw,
    )?;
    for input in inputs {
        let Ok(facts) = crate::input::flatten(ir, command, &input) else {
            continue;
        };
        if guard.is_some_and(|guard| !matches!(facts.decide(guard), Decision::Satisfied)) {
            continue;
        }
        if !reachable(command, &facts).contains(&index)
            || answered_by_held_refusal(ir, command, outcome, entity, &facts)
        {
            continue;
        }
        let Some(broken) = owed
            .iter()
            .find(|held| matches!(facts.decide(&held.predicate), Decision::Refuted(_)))
        else {
            continue;
        };
        if admitted_inputs(ir, command, vec![input.clone()]).is_empty() {
            continue;
        }
        let sent = read_paths(&[&broken.predicate])
            .into_iter()
            .filter_map(|path| node_at(&input, &path).map(|node| (path.to_string(), node.clone())))
            .collect();
        return Ok(Some(Outside {
            statement: broken.statement.clone(),
            input: sent,
        }));
    }
    Ok(None)
}

/// The choices that make the base satisfy `constraints` ([`repair`]), with every leaf in `frozen`
/// kept at its base: empty where the base already does, `None` where no candidate of the bounded
/// walk does; and how many candidates were tried.
///
/// A list's length is a choice here only where an invariant counts the list; an omission never
/// is. At a further instance each numeric literal is tried moved by the instance's ordinal first,
/// so an invariant that bounds a leaf without pinning it (`start >= 5`) leaves two instances apart
/// (rule 5).
fn solve(
    builder: &mut Builder<'_>,
    command: &ResolvedCommand,
    constraints: &[&Predicate],
    frozen: &BTreeSet<FactPath>,
) -> Result<(Option<BTreeMap<FactPath, Choice>>, usize), WitnessGap> {
    let ir = builder.ir;
    let holds = |input: &BTreeMap<String, Node>| {
        !admitted_inputs(ir, command, vec![input.clone()]).is_empty()
            && crate::input::flatten(ir, command, input).is_ok_and(|facts| {
                constraints
                    .iter()
                    .all(|constraint| !matches!(facts.decide(constraint), Decision::Refuted(_)))
            })
    };
    if holds(&builder.input(command, &BTreeMap::new())?) {
        return Ok((Some(BTreeMap::new()), 1));
    }
    let ordinal = f64::from(u32::try_from(builder.distinction.get()).unwrap_or(u32::MAX));
    let mut ladders: BTreeMap<FactPath, Vec<Choice>> = BTreeMap::new();
    for path in read_paths(constraints) {
        if frozen.contains(&path) {
            continue;
        }
        let Some((leaf, at_base)) = builder.leaves.get(&path) else {
            continue;
        };
        let literals = literals_at(constraints, &path);
        let mut alternatives =
            alternatives(leaf, at_base, &literals, ordered_at(constraints, &path));
        if let (Leaf::Number { integral }, true) = (leaf, ordinal > 0.0) {
            let moved: Vec<Node> = literals
                .iter()
                .filter_map(FactValue::as_number)
                .filter_map(|literal| Number::new(literal.get() + ordinal).ok())
                .filter(|moved| !*integral || moved.is_integral())
                .map(Node::Number)
                .filter(|moved| moved != at_base)
                .collect();
            for value in moved.into_iter().rev() {
                alternatives.retain(|known| known != &value);
                alternatives.insert(0, value);
            }
        }
        if let (Leaf::Text, Node::Text(base)) = (leaf, at_base) {
            let invariants = builder.invariants.get(&path).map_or(&[][..], Vec::as_slice);
            for text in text_alternatives(constraints, invariants, &path, base) {
                let node = Node::Text(text);
                if &node != at_base && !alternatives.contains(&node) {
                    alternatives.push(node);
                }
            }
        }
        if !alternatives.is_empty() {
            ladders.insert(path, alternatives.into_iter().map(Choice::Value).collect());
        }
    }
    equality_copies(builder, constraints, true, &mut ladders);
    offset_copies(builder, constraints, &mut ladders);
    count_ladders(builder, constraints, &mut ladders);
    // Values, and the length of a list an invariant counts; an omission is a guard's to vary.
    let counted_lists: BTreeSet<FactPath> =
        read_paths(constraints).iter().filter_map(counted).collect();
    let ladders: Vec<(FactPath, Vec<Choice>)> = ladders
        .into_iter()
        .filter(|(path, _)| !frozen.contains(path))
        .map(|(path, ladder)| {
            let kept: Vec<Choice> = ladder
                .into_iter()
                .filter(|choice| match choice {
                    Choice::Value(_) => true,
                    Choice::Elements(_) => counted_lists.contains(&path),
                    Choice::Omit | Choice::Null | Choice::Keyed(_) => false,
                })
                .collect();
            (path, kept)
        })
        .filter(|(_, ladder)| !ladder.is_empty())
        .collect();
    let total = product(&ladders);
    let mut index = 1;
    while index < total && index < MAX_CANDIDATES.saturating_mul(MAX_ENUMERATED_PER_CANDIDATE) {
        let mut overrides = BTreeMap::new();
        let mut remaining = index;
        for (path, alternatives) in &ladders {
            let radix = alternatives.len() + 1;
            let chosen = remaining % radix;
            remaining /= radix;
            if chosen > 0 {
                overrides.insert(path.clone(), alternatives[chosen - 1].clone());
            }
        }
        if holds(&builder.input(command, &overrides)?) {
            return Ok((Some(overrides), index + 1));
        }
        index += 1;
    }
    Ok((None, index))
}

/// Whether every newtype invariant recorded at a leaf, and its alphabet, hold for its base
/// witness, read as `value`.
///
/// Only `True` admits: an invariant the base leaves `Unknown` or refutes is one `admitted_inputs`
/// would refuse the whole input for. A value that is no scalar is left to that check.
fn admits_base(invariants: &[Predicate], alphabet: Option<&String>, base: &Node) -> bool {
    if let (Some(alphabet), Node::Text(text)) = (alphabet, base) {
        if !text.chars().all(|character| alphabet.contains(character)) {
            return false;
        }
    }
    let fact = match base {
        Node::Text(text) => FactValue::Text(text.clone()),
        Node::Number(number) => FactValue::Number(*number),
        Node::Bool(value) => FactValue::Bool(*value),
        _ => return true,
    };
    let mut facts = ess_primitives::facts::FactStore::new();
    facts.set(
        FactPath::new("value").expect("the newtype pseudo-field is a fact path"),
        fact,
    );
    invariants
        .iter()
        .all(|invariant| invariant.evaluate(&facts).is_satisfied())
}

/// `L′`: `L` with one character replaced by `x` (by `y` where it is `x`) — the last for
/// `starts_with`, the first for `ends_with`, the middle one (index ⌊n/2⌋) for `contains`.
///
/// No longer than `L` in bytes and different from it, so `L` is not a prefix, suffix or substring
/// of it: it refutes its own operator. The position keeps the rest of `L`, so a newtype invariant
/// written on the same affix — `starts_with: "+"` under `starts_with: "+44"` — still holds for it.
fn refuting(op: TextOp, literal: &str) -> Option<String> {
    let mut characters: Vec<char> = literal.chars().collect();
    let last = characters.len().checked_sub(1)?;
    let index = match op {
        TextOp::StartsWith => last,
        TextOp::EndsWith => 0,
        TextOp::Contains => characters.len() / 2,
    };
    characters[index] = if characters[index] == 'x' { 'y' } else { 'x' };
    Some(characters.into_iter().collect())
}

/// The text candidates rule 3 adds for string operators at `path`, after the literals: each
/// guard's compositions, then each newtype invariant's, then each literal's `L′`, then each
/// case-insensitive literal with one character changed.
fn text_alternatives(
    guards: &[&Predicate],
    invariants: &[Predicate],
    path: &FactPath,
    base: &str,
) -> Vec<String> {
    let per_guard = text_matches_at(guards, path);
    let mut found = Vec::new();
    for reads in &per_guard {
        found.extend(compositions(reads, base));
    }
    let value = FactPath::new("value").expect("the newtype pseudo-field is a fact path");
    for invariant in invariants {
        let mut reads = Vec::new();
        text_reads(invariant, &value, true, &mut reads);
        found.extend(compositions(&reads, base));
    }
    let mut seen: Vec<(TextOp, &str)> = Vec::new();
    for read in per_guard.iter().flatten() {
        if !seen.contains(&(read.op, read.literal.as_str())) {
            seen.push((read.op, &read.literal));
            found.extend(refuting(read.op, &read.literal));
        }
    }
    // A fold literal with one character changed: the refuting side of a case-insensitive guard.
    let members = fold_literals_at(guards, path);
    for literal in &members {
        found.extend(fold_refuting(literal, &members));
        found.extend(unicode_refuting(literal));
    }
    found
}

/// The values one leaf is tried at, beside the base value it already carries, in the order they are
/// tried.
///
/// Derived from what the guard writes, never from a range this module imagines. The one addition is
/// `0` and `-1` for a number: a guard that compares two facts writes no literal at all, and those
/// two are the values that decide sign and truthiness — which is what `> 0`, `>= 0` and a bare
/// truthiness test are made of.
///
/// `base` is what this leaf already holds at its [`Distinction`], and it is excluded rather than
/// assumed to be the plain one: the first candidate is the base witness, so offering the same value
/// again spends a try on a decision already taken.
fn alternatives(leaf: &Leaf, base: &Node, literals: &[FactValue], ordered: bool) -> Vec<Node> {
    let mut values = Vec::new();
    let mut push = |value: Node| {
        if &value != base && !values.contains(&value) {
            values.push(value);
        }
    };
    match leaf {
        Leaf::Number { integral } => {
            let mut numbers: Vec<Number> = Vec::new();
            for literal in literals {
                if let Some(number) = literal.as_number() {
                    // A literal binary64 does not carry — an `Integer` beyond 2^53 a row holds
                    // (beyond10x/ess#413) — is stepped exactly; its binary64 neighbours would name
                    // another value. Every literal binary64 carries keeps its candidates.
                    if Number::new(number.get()).ok() == Some(number) {
                        numbers.extend(
                            [number.get(), number.get() + 1.0, number.get() - 1.0]
                                .into_iter()
                                .filter_map(|value| Number::new(value).ok()),
                        );
                    } else {
                        numbers.extend(
                            [
                                Some(number),
                                number.checked_add(Number::from(1_i64)),
                                number.checked_add(Number::from(-1_i64)),
                            ]
                            .into_iter()
                            .flatten(),
                        );
                    }
                }
            }
            numbers.extend(
                [0.0, -1.0]
                    .into_iter()
                    .filter_map(|value| Number::new(value).ok()),
            );
            for candidate in numbers {
                if !*integral || candidate.is_integral() {
                    push(Node::Number(candidate));
                }
            }
        }
        Leaf::Bool => push(Node::Bool(!matches!(base, Node::Bool(true)))),
        Leaf::Json => {}
        Leaf::Text => {
            let texts: Vec<&str> = literals.iter().filter_map(FactValue::as_text).collect();
            for text in &texts {
                push(Node::Text((*text).to_owned()));
            }
            if ordered {
                // Text orders by its bytes (ess#94), so a literal decides at a boundary like a
                // number does: the literal itself, the literal with one byte appended — the
                // nearest text above it that is still recognisably the guard's own — and the empty
                // text, which is below every other.
                for text in &texts {
                    push(Node::Text(format!("{text}{TEXT_STEP}")));
                }
                if !texts.is_empty() {
                    push(Node::Text(String::new()));
                }
            }
        }
        Leaf::Timestamp => {
            let (current, texts): (Vec<&str>, Vec<&str>) = literals
                .iter()
                .filter_map(FactValue::as_text)
                .partition(|text| CurrentTime::parse(text).is_some());
            for value in current_time_alternatives(&current) {
                push(value);
            }
            for text in &texts {
                push(Node::Text((*text).to_owned()));
            }
            if ordered {
                // An ordering decides at a boundary, so each instant the guard writes is tried a
                // second either side; two facts ordered against each other write none, and a day
                // either side of the base is what moves one past the other.
                let steps = texts.iter().map(|text| (*text, 1)).chain(match base {
                    Node::Text(text) => Some((text.as_str(), SECONDS_PER_DAY)),
                    _ => None,
                });
                for (text, seconds) in steps {
                    let Some(instant) = Rfc3339Instant::parse_rfc3339(text) else {
                        continue;
                    };
                    for step in [seconds, -seconds] {
                        if let Some(moved) = instant.plus_seconds(step) {
                            push(Node::Text(moved.to_rfc3339()));
                        }
                    }
                }
            }
        }
        Leaf::Enum { variants } => {
            for variant in variants {
                push(Node::Text(variant.clone()));
            }
        }
    }
    values
}

/// The instants a `Timestamp` compared with the current time is tried at (beyond10x/ess#171): a
/// second either side of each boundary, against the reference instant synthesis decides such a
/// guard at ([`crate::now_offset::reference`]), and never the boundary itself.
///
/// The boundary is what a latency flips: `starts_at >= now` holds of an input sent at the moment it
/// names only if the target reads its clock at that same moment, and never does. A second inside
/// and a second outside decide the same way for any target that handles the request within a
/// second of its being sent. The operand's text itself is no instant and is never tried.
fn current_time_alternatives(literals: &[&str]) -> Vec<Node> {
    let reference = crate::now_offset::reference();
    let mut values = Vec::new();
    for literal in literals {
        let Some(boundary) = CurrentTime::parse(literal).and_then(|now| now.at(reference)) else {
            continue;
        };
        for step in [-1, 1] {
            if let Some(moved) = boundary.plus_seconds(step) {
                values.push(Node::Text(moved.to_rfc3339()));
            }
        }
    }
    values
}

/// The most elements a base witness holds for a list read by position. A guard reading
/// `tags.100000` is not met by building a hundred thousand elements; it is refused as undecidable.
const MAX_POSITIONAL_ELEMENTS: usize = MAX_CANDIDATES;

/// What an ordered text literal is extended by to make a text above it.
const TEXT_STEP: char = 'a';

/// The number every numeric witness starts at.
const BASE_NUMBER: f64 = 1.0;

/// The boolean every boolean witness starts at.
const BASE_BOOL: bool = true;

/// The day the first `Timestamp` witness lands on. A constant, so nothing here reads a clock.
///
/// A further instance takes the next day of the same month, which is why the month is written here
/// and the day is not.
const BASE_TIMESTAMP_MONTH: &str = "2020-01";

/// How many instances a `Timestamp` witness can be told apart by, before the days repeat.
///
/// Twenty-eight, because every month has a twenty-eighth and no month has a thirty-second: a witness
/// that is not a date is a witness a target refuses for a reason that has nothing to do with what
/// the scenario tests.
const DISTINGUISHABLE_DAYS: usize = 28;

/// One day, the step a `Timestamp` witness moves by when two facts are ordered against each other.
const SECONDS_PER_DAY: i64 = 86_400;

/// The number of seconds the first `Duration` witness carries.
const BASE_DURATION_SECONDS: usize = 1;

/// The byte the first `Bytes` witness carries, encoded base64 as `AA==`.
const BASE_BYTE: u8 = 0;

/// Builds one input from the declared types, recording where a candidate could vary it.
#[derive(Clone)]
struct Builder<'ir> {
    ir: &'ir EssIr,
    /// Which instance the input is for.
    distinction: Distinction,
    /// Every path at which a declared list is built with its element as well, so the element's
    /// leaves are recorded and a [`Choice::Elements`] has something to put there.
    ///
    /// Only the lists a guard reads. Expanding every list would walk into every element type, and
    /// a type that refers to itself through a list — finite today because its list is empty —
    /// would stop being witnessable.
    expand: BTreeSet<FactPath>,
    /// The lists a guard reads by position, with how many elements the base must hold for every
    /// such read to land (ess#94). The base carries them, rather than a candidate: a read that
    /// misses is `Unknown`, and an `Unknown` ends the search before a candidate is reached.
    positional: BTreeMap<FactPath, usize>,
    /// Every scalar the input holds, by the fact path that reads it, with the base value it took.
    ///
    /// The value is kept beside the leaf because the ladder is built relative to it, and at a
    /// further [`Distinction`] the base is not the one this module's constants name.
    leaves: BTreeMap<FactPath, (Leaf, Node)>,
    /// Every expanded path that holds a declared list.
    lists: BTreeSet<FactPath>,
    /// The declared element type of each list in [`Self::lists`], so a candidate can be widened
    /// with elements built at positions of their own (`quantified_first`).
    elements: BTreeMap<FactPath, ResolvedTypeRef>,
    /// Every recorded path that holds a map with one entry in its base (beyond10x/ess#196): what a
    /// `.count` guard over it varies by [`Choice::Elements`].
    maps: BTreeSet<FactPath>,
    /// The declared types being built on the way down to the current value, outermost first.
    building: Vec<String>,
    /// The input paths a `sets:` or payload value copies whole: a list at or under one holds one
    /// element in the base rather than `[]`, as a map holds one entry (beyond10x/ess#196).
    copied: BTreeSet<FactPath>,
    /// Whether the value being built is already inside the one entry a type that refers to itself
    /// through a map or a copied list is unfolded to.
    unfolded: bool,
    /// Every path that holds an `Optional` member of an input or of a struct, which a
    /// [`Choice::Omit`] can leave out.
    optionals: BTreeSet<FactPath>,
    /// The invariants of every newtype a recorded leaf is declared through, at any depth, by the
    /// leaf's fact path and read against `value`: what the invariant-composed text candidates are
    /// built from, so a refuting candidate survives [`admitted_inputs`].
    invariants: BTreeMap<FactPath, Vec<Predicate>>,
    /// The effective alphabet of every text a declared newtype chain constrains, by path: the
    /// outermost alphabet's characters every inner one also holds. Recorded inside a union as
    /// well, because a value there must be legal even where no guard can vary it.
    alphabets: BTreeMap<FactPath, String>,
    /// The effective prefix of every text a declared newtype chain constrains, by path: the
    /// longest any layer declares (ess/15). Recorded where alphabets are, for the same reason.
    prefixes: BTreeMap<FactPath, String>,
    /// Every recorded leaf declared `String`, the one text that has a length. [`Leaf::Text`] also
    /// covers `Uuid`, `Duration` and `Bytes`.
    strings: BTreeSet<FactPath>,
    /// Each `String` leaf's base from rules 2 and 3 — its own path, mapped into its alphabet —
    /// which is never empty and is what a resize of an empty text cycles.
    plain_texts: BTreeMap<FactPath, String>,
    /// The authored `example:` of each command input, used as that input's base at
    /// [`Distinction::PLAIN`] only. A struct's example (ess/33) adds each declared member it names
    /// here, at `<path>.<member>`, when the struct is built.
    examples: BTreeMap<FactPath, Node>,
    /// The base each leaf an example replaced would have taken without it, and the next
    /// instance's, by path: tried on the leaf's ladder where the example is a literal a guard
    /// compares it with, so a `!=` against the example's own value is still refuted by some
    /// candidate.
    unexampled: BTreeMap<FactPath, Vec<Node>>,
    /// The `Optional` members a struct's example (ess/33) leaves out, which the base leaves out
    /// too.
    left_out: BTreeSet<FactPath>,
    /// The paths the guards being witnessed read. An `Optional` member a struct's example leaves
    /// out, or writes `null`, is filled where one of them reaches it, as rule 1 fills any optional
    /// a guard reads.
    read: BTreeSet<FactPath>,
    /// The invariants of every struct a recorded value is declared as, at any depth, each read
    /// moved under the path the struct is built at: `start < 5` of a `Window` at `window` reads
    /// `window.start < 5` (beyond10x/ess#234). What [`repair`] solves the base for.
    struct_invariants: Vec<Predicate>,
    /// The choices [`repair`] made so the base satisfies the invariants over the input, by path:
    /// the value each of those leaves takes in place of its own witness, and the length of each
    /// list an invariant counts, in every candidate.
    fixed: BTreeMap<FactPath, Choice>,
    /// The base each leaf [`repair`] fixed would have taken without it, by path: tried on the
    /// leaf's ladder as well, so a guard whose literal the repair moved the base onto is still
    /// refuted by some candidate.
    unrepaired: BTreeMap<FactPath, Node>,
    /// How many `Optional` layers the value being built is inside: above zero, a primitive whose
    /// witness comes from the instance alone takes one [`apart`] from the required leaves'
    /// (beyond10x/ess#546).
    optional_depth: usize,
    /// Each such leaf inside an `Optional`, numbered in the order the base witness first reaches
    /// it, so two of them are kept apart as well.
    apart_ordinals: BTreeMap<FactPath, usize>,
    /// What each write made while an [`entry`](Self::entry) attempt is open replaced, newest last,
    /// so an attempt that fails is undone in place rather than built on a copy of the whole
    /// builder. Empty whenever no attempt is open.
    journal: Vec<Undo>,
    /// How many [`entry`](Self::entry) attempts are open: writes are journalled above zero only.
    attempts: usize,
}

/// One write [`Builder::entry`]'s attempt made, with what it replaced: the key's prior value where
/// the write may overwrite one, or nothing where it only ever adds the key.
#[derive(Clone)]
enum Undo {
    Leaf(FactPath, Option<(Leaf, Node)>),
    List(FactPath),
    Element(FactPath, Option<ResolvedTypeRef>),
    Map(FactPath),
    Optional(FactPath),
    Invariants(FactPath, Option<Vec<Predicate>>),
    Alphabet(FactPath),
    Prefix(FactPath),
    StringLeaf(FactPath),
    PlainText(FactPath, Option<String>),
    Example(FactPath, Option<Node>),
    Unexampled(FactPath, Option<Vec<Node>>),
    LeftOut(FactPath),
    StructInvariant,
    Unrepaired(FactPath, Option<Node>),
    ApartOrdinal(FactPath),
}

/// Puts `path` in `map` back to `prior`: its value before the write, or absent.
fn restore<V>(map: &mut BTreeMap<FactPath, V>, path: FactPath, prior: Option<V>) {
    match prior {
        Some(value) => {
            map.insert(path, value);
        }
        None => {
            map.remove(&path);
        }
    }
}

#[cfg(debug_assertions)]
thread_local! {
    /// Whether [`Builder::entry`] runs as the clone-based reference its in-place build is checked
    /// against, in debug builds only.
    static REFERENCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl<'ir> Builder<'ir> {
    fn new(
        ir: &'ir EssIr,
        distinction: Distinction,
        expand: BTreeSet<FactPath>,
        positional: BTreeMap<FactPath, usize>,
    ) -> Self {
        Self {
            ir,
            distinction,
            expand,
            positional,
            leaves: BTreeMap::new(),
            lists: BTreeSet::new(),
            elements: BTreeMap::new(),
            maps: BTreeSet::new(),
            building: Vec::new(),
            copied: BTreeSet::new(),
            unfolded: false,
            optionals: BTreeSet::new(),
            invariants: BTreeMap::new(),
            alphabets: BTreeMap::new(),
            prefixes: BTreeMap::new(),
            strings: BTreeSet::new(),
            plain_texts: BTreeMap::new(),
            examples: BTreeMap::new(),
            unexampled: BTreeMap::new(),
            left_out: BTreeSet::new(),
            read: BTreeSet::new(),
            struct_invariants: Vec::new(),
            fixed: BTreeMap::new(),
            unrepaired: BTreeMap::new(),
            optional_depth: 0,
            apart_ordinals: BTreeMap::new(),
            journal: Vec::new(),
            attempts: 0,
        }
    }

    /// Journals the write `undo` describes, while an [`entry`](Self::entry) attempt is open.
    fn note(&mut self, undo: impl FnOnce() -> Undo) {
        if self.attempts > 0 {
            self.journal.push(undo());
        }
    }

    /// Undoes every write journalled after the first `mark` entries, newest first.
    fn undo_to(&mut self, mark: usize) {
        while self.journal.len() > mark {
            let Some(undo) = self.journal.pop() else {
                break;
            };
            match undo {
                Undo::Leaf(path, prior) => restore(&mut self.leaves, path, prior),
                Undo::List(path) => {
                    self.lists.remove(&path);
                }
                Undo::Element(path, prior) => restore(&mut self.elements, path, prior),
                Undo::Map(path) => {
                    self.maps.remove(&path);
                }
                Undo::Optional(path) => {
                    self.optionals.remove(&path);
                }
                Undo::Invariants(path, prior) => restore(&mut self.invariants, path, prior),
                Undo::Alphabet(path) => {
                    self.alphabets.remove(&path);
                }
                Undo::Prefix(path) => {
                    self.prefixes.remove(&path);
                }
                Undo::StringLeaf(path) => {
                    self.strings.remove(&path);
                }
                Undo::PlainText(path, prior) => restore(&mut self.plain_texts, path, prior),
                Undo::Example(path, prior) => restore(&mut self.examples, path, prior),
                Undo::Unexampled(path, prior) => restore(&mut self.unexampled, path, prior),
                Undo::LeftOut(path) => {
                    self.left_out.remove(&path);
                }
                Undo::StructInvariant => {
                    self.struct_invariants.pop();
                }
                Undo::Unrepaired(path, prior) => restore(&mut self.unrepaired, path, prior),
                Undo::ApartOrdinal(path) => {
                    self.apart_ordinals.remove(&path);
                }
            }
        }
    }

    /// Whether `other` holds the same state as this builder: every field but the journal.
    #[cfg(debug_assertions)]
    fn same_state(&self, other: &Self) -> bool {
        let Self {
            ir,
            distinction,
            expand,
            positional,
            leaves,
            lists,
            elements,
            maps,
            building,
            copied,
            unfolded,
            optionals,
            invariants,
            alphabets,
            prefixes,
            strings,
            plain_texts,
            examples,
            unexampled,
            left_out,
            read,
            struct_invariants,
            fixed,
            unrepaired,
            optional_depth,
            apart_ordinals,
            journal: _,
            attempts: _,
        } = self;
        std::ptr::eq(*ir, other.ir)
            && *distinction == other.distinction
            && *expand == other.expand
            && *positional == other.positional
            && *leaves == other.leaves
            && *lists == other.lists
            && *elements == other.elements
            && *maps == other.maps
            && *building == other.building
            && *copied == other.copied
            && *unfolded == other.unfolded
            && *optionals == other.optionals
            && *invariants == other.invariants
            && *alphabets == other.alphabets
            && *prefixes == other.prefixes
            && *strings == other.strings
            && *plain_texts == other.plain_texts
            && *examples == other.examples
            && *unexampled == other.unexampled
            && *left_out == other.left_out
            && *read == other.read
            && *struct_invariants == other.struct_invariants
            && *fixed == other.fixed
            && *unrepaired == other.unrepaired
            && *optional_depth == other.optional_depth
            && *apart_ordinals == other.apart_ordinals
    }

    /// A copy of the whole builder, counted ([`builders_cloned`]).
    fn copy(&self) -> Self {
        CLONED.with(|cloned| cloned.set(cloned.get() + 1));
        self.clone()
    }

    /// This builder, filling the example-absent members `read` reaches ([`Builder::read`]).
    fn reading(mut self, read: BTreeSet<FactPath>) -> Self {
        self.read = read;
        self
    }

    /// The value [`repair`] fixed the leaf at `path` to, where it fixed one.
    fn fixed_value(&self, path: &FactPath) -> Option<&Node> {
        match self.fixed.get(path) {
            Some(Choice::Value(value)) => Some(value),
            _ => None,
        }
    }

    /// The base of the leaf at `path`: the value [`repair`] fixed there, with `own` kept as its
    /// unrepaired witness when `record`; otherwise `own`.
    fn repaired(&mut self, path: &FactPath, own: Node, record: bool) -> Node {
        match self.fixed_value(path).cloned() {
            Some(fixed) => {
                if record {
                    let prior = self.unrepaired.insert(path.clone(), own);
                    self.note(|| Undo::Unrepaired(path.clone(), prior));
                }
                fixed
            }
            None => own,
        }
    }

    /// One whole command input, with `overrides` applied at the paths they name.
    fn input(
        &mut self,
        command: &ResolvedCommand,
        overrides: &BTreeMap<FactPath, Choice>,
    ) -> Result<BTreeMap<String, Node>, WitnessGap> {
        BUILT.with(|built| built.set(built.get() + 1));
        self.begin_input(command);
        let mut input = BTreeMap::new();
        for field in &command.input {
            if let Some(value) = self.input_field(field, overrides)? {
                input.insert(field.name.clone(), value);
            }
        }
        Ok(input)
    }

    /// The top-level fields of [`Self::input`] that `overrides` lie in, each built as `input`
    /// builds it (`None`: left out). A field's value depends on the overrides inside it alone,
    /// so every other field is the one `input` builds without overrides.
    fn fields(
        &mut self,
        command: &ResolvedCommand,
        overrides: &BTreeMap<FactPath, Choice>,
    ) -> Result<BTreeMap<String, Option<Node>>, WitnessGap> {
        self.begin_input(command);
        let mut built = BTreeMap::new();
        for field in &command.input {
            if overrides
                .keys()
                .any(|path| path.segments().first() == Some(&field.name))
            {
                built.insert(field.name.clone(), self.input_field(field, overrides)?);
            }
        }
        Ok(built)
    }

    /// What [`Self::input`] sets before it builds a field.
    fn begin_input(&mut self, command: &ResolvedCommand) {
        // Examples are the base at the plain instance only: an example is one value, and rule 5
        // needs instances that differ.
        if self.distinction == Distinction::PLAIN {
            self.examples = command
                .examples
                .iter()
                .filter_map(|(name, example)| {
                    FactPath::new(name).ok().map(|path| (path, example.clone()))
                })
                .collect();
            self.left_out.clear();
        }
        self.copied = copied_inputs(command);
    }

    /// One top-level field of [`Self::input`]: its value, or `None` where it is left out.
    fn input_field(
        &mut self,
        field: &ess_compiler::ir::ResolvedField,
        overrides: &BTreeMap<FactPath, Choice>,
    ) -> Result<Option<Node>, WitnessGap> {
        let path = FactPath::new(&field.name).map_err(|_| WitnessGap {
            path: field.name.clone(),
            type_ref: field.type_ref.to_string(),
            reason: "is named in a way no fact path can spell, so no guard could read it",
        })?;
        self.member(&field.type_ref, &path, overrides, 0, true)
    }

    /// One member of an input or a struct: its value, or `None` where a candidate leaves an
    /// `Optional` member out.
    fn member(
        &mut self,
        type_ref: &ResolvedTypeRef,
        path: &FactPath,
        overrides: &BTreeMap<FactPath, Choice>,
        depth: usize,
        record: bool,
    ) -> Result<Option<Node>, WitnessGap> {
        if type_ref.is_optional() {
            if record && self.optionals.insert(path.clone()) {
                self.note(|| Undo::Optional(path.clone()));
            }
            // A member a struct's example (ess/33) leaves out, or writes `null`, is so in the
            // base too, unless a guard reads it: rule 1 fills an optional a guard reads, so the
            // guard is decided rather than `Unknown` and keeps its ladder.
            let read = self
                .read
                .iter()
                .any(|at| at.segments().starts_with(path.segments()));
            if read && matches!(self.examples.get(path), Some(Node::Null)) {
                let prior = self.examples.remove(path);
                self.note(|| Undo::Example(path.clone(), prior));
            }
            match overrides.get(path) {
                Some(Choice::Omit) => return Ok(None),
                Some(Choice::Null) => return Ok(Some(Node::Null)),
                None if !read && self.left_out.contains(path) => return Ok(None),
                None if !read && matches!(self.examples.get(path), Some(Node::Null)) => {
                    return Ok(Some(Node::Null))
                }
                _ => {}
            }
            // Absence is the base case of a type that refers to itself through `Optional`
            // (beyond10x/ess#416): filling this member would build a type already under
            // construction again, the same way, to the depth limit.
            if rebuilds(self.ir, type_ref, &self.building) {
                return Ok(None);
            }
        }
        self.value(type_ref, path, overrides, depth, record)
            .map(Some)
    }

    /// The base of one primitive leaf, recorded: its path mapped into its alphabet (rule 2), or
    /// the input's example at the plain instance.
    /// `base` spelt as the leaf at `path` declares: its prefix in front (ess/15), then mapped into
    /// its alphabet (ess/11). Every character of the prefix is in the alphabet, which validation
    /// holds, so mapping keeps it.
    fn declared_spelling(&self, path: &FactPath, base: Node) -> Node {
        let mut base = base;
        if let (Node::Text(text), Some(prefix)) = (&base, self.prefixes.get(path)) {
            base = Node::Text(with_prefix(text, prefix));
        }
        if let (Node::Text(text), Some(alphabet)) = (&base, self.alphabets.get(path)) {
            base = Node::Text(into_alphabet(text, alphabet));
        }
        base
    }

    fn primitive(&mut self, name: Primitive, path: &FactPath, record: bool) -> Node {
        let mut base = primitive_value(name, path, self.distinction);
        if self.optional_depth > 0 && has_apart(name) {
            let ordinal = if let Some(&ordinal) = self.apart_ordinals.get(path) {
                ordinal
            } else {
                let next = self.apart_ordinals.len();
                self.apart_ordinals.insert(path.clone(), next);
                self.note(|| Undo::ApartOrdinal(path.clone()));
                next
            };
            base = apart(name, self.distinction, ordinal);
        }
        base = self.declared_spelling(path, base);
        if name == Primitive::String {
            if let Node::Text(plain) = &base {
                let prior = self.plain_texts.insert(path.clone(), plain.clone());
                self.note(|| Undo::PlainText(path.clone(), prior));
            }
            if record && self.strings.insert(path.clone()) {
                self.note(|| Undo::StringLeaf(path.clone()));
            }
        }
        if let Some(example) = self.examples.get(path).cloned() {
            if record {
                // The next instance's witness too, for an example that is the leaf's own witness:
                // `PT1S` for a `Duration` is both (adversary pass 1 of
                // story:a-text-inequality-against-an-example-is-refuted).
                let next = Distinction::further(self.distinction.get() + 1);
                let next = self.declared_spelling(path, primitive_value(name, path, next));
                let prior = self.unexampled.insert(path.clone(), vec![base, next]);
                self.note(|| Undo::Unexampled(path.clone(), prior));
            }
            base = example;
        }
        let base = self.repaired(path, base, record);
        if record {
            let prior = self
                .leaves
                .insert(path.clone(), (Leaf::of_primitive(name), base.clone()));
            self.note(|| Undo::Leaf(path.clone(), prior));
        }
        base
    }

    /// The one element of a copied list, or the value of a map's entry, built at `<path>.0`; or
    /// `None` where it has none, and then nothing the attempt recorded is kept.
    ///
    /// A value that reaches a type already being built is unfolded once — `{name, children:
    /// {"children": {name, children: {}}}}` — and every map and copied list inside that one entry is
    /// empty, so a type that refers to itself through a map keeps a finite witness (beyond10x/ess#196).
    fn entry(
        &mut self,
        of: &ResolvedTypeRef,
        path: &FactPath,
        overrides: &BTreeMap<FactPath, Choice>,
        depth: usize,
        record: bool,
    ) -> Option<Node> {
        let recursive = reaches(self.ir, of, &self.building);
        if recursive && self.unfolded {
            return None;
        }
        #[cfg(debug_assertions)]
        if REFERENCE.with(std::cell::Cell::get) {
            return self.entry_on_a_copy(recursive, of, path, overrides, depth, record);
        }
        // Checked in debug builds: the attempt below leaves this builder exactly as building the
        // element on a copy, kept only on success, left it. Checked at the outermost attempt, whose
        // copy-built reference builds every attempt inside it on a copy as well, so each nested
        // attempt's effect is compared too and the check costs one more build, not one per level.
        #[cfg(debug_assertions)]
        let checked = (self.attempts == 0).then(|| {
            let mut reference = self.clone();
            REFERENCE.with(|flag| flag.set(true));
            let expected = reference.entry_on_a_copy(recursive, of, path, overrides, depth, record);
            REFERENCE.with(|flag| flag.set(false));
            (expected, reference)
        });
        // Built on this builder itself; a failed attempt undoes what it wrote.
        let unfolded = self.unfolded;
        let mark = self.journal.len();
        self.unfolded |= recursive;
        self.attempts += 1;
        let built = self.value(of, &path.child("0"), overrides, depth + 1, record);
        self.attempts -= 1;
        self.unfolded = unfolded;
        let value = if let Ok(value) = built {
            // Kept for an attempt still open around this one, which may yet be undone.
            if self.attempts == 0 {
                self.journal.clear();
            }
            Some(value)
        } else {
            self.undo_to(mark);
            None
        };
        #[cfg(debug_assertions)]
        if let Some((expected, reference)) = checked {
            assert!(
                value == expected && self.same_state(&reference),
                "the element at {path} was built in place differently from on a copy"
            );
        }
        value
    }

    /// [`entry`](Self::entry) as it was built before it built in place: on a copy of the whole
    /// builder, which replaces this one only when the element builds. The reference the in-place
    /// build is checked against in debug builds.
    #[cfg(debug_assertions)]
    fn entry_on_a_copy(
        &mut self,
        recursive: bool,
        of: &ResolvedTypeRef,
        path: &FactPath,
        overrides: &BTreeMap<FactPath, Choice>,
        depth: usize,
        record: bool,
    ) -> Option<Node> {
        let mut probe = self.clone();
        probe.unfolded |= recursive;
        let value = probe
            .value(of, &path.child("0"), overrides, depth + 1, record)
            .ok()?;
        probe.unfolded = self.unfolded;
        *self = probe;
        Some(value)
    }

    /// Whether `path` is, or lies inside, an input a branch copies whole.
    fn is_copied(&self, path: &FactPath) -> bool {
        self.copied
            .iter()
            .any(|copied| path.segments().starts_with(copied.segments()))
    }

    /// One value of `List<of>` at `path`: `[]`, unless a guard reads into it (rule 3) or a branch
    /// copies it (beyond10x/ess#196), where it holds one element. An input's example (ess/31) is
    /// the value wherever no guard reads into the list.
    fn list(
        &mut self,
        of: &ResolvedTypeRef,
        path: &FactPath,
        overrides: &BTreeMap<FactPath, Choice>,
        depth: usize,
        record: bool,
    ) -> Result<Node, WitnessGap> {
        if !record || !self.expand.contains(path) {
            // A list input's example (ess/31) is sent as written, at the plain instance only, as a
            // scalar's is; a copy of it holds every element it names.
            if let Some(example) = self.examples.get(path) {
                return Ok(example.clone());
            }
            // A copied list holds one element, so a target that drops it, or anything inside it,
            // fails the copy's assertion; a guard's list keeps the ladders below.
            if record && self.is_copied(path) {
                if let Some(element) = self.entry(of, path, overrides, depth, record) {
                    return Ok(Node::Seq(vec![element]));
                }
            }
            return Ok(Node::Seq(Vec::new()));
        }
        if let Some(&held) = self
            .positional
            .get(path)
            .filter(|&&held| held <= MAX_POSITIONAL_ELEMENTS)
        {
            let mut elements = Vec::with_capacity(held);
            for ordinal in 0..held {
                let at = path.child(&ordinal.to_string());
                elements.push(self.value(of, &at, overrides, depth + 1, record)?);
            }
            return Ok(Node::Seq(elements));
        }
        if self.lists.insert(path.clone()) {
            self.note(|| Undo::List(path.clone()));
        }
        let prior = self.elements.insert(path.clone(), of.clone());
        self.note(|| Undo::Element(path.clone(), prior));
        // Built even where the base keeps the list empty, so its leaves are recorded
        // before any ladder is drawn.
        let element = self.value(of, &path.child("0"), overrides, depth + 1, record)?;
        if let Some(Choice::Keyed(keyed)) = overrides.get(path) {
            return self.keyed(of, path, element, keyed, depth).map(Node::Seq);
        }
        // A length the repaired base carries (an invariant counts the list) is the base's; a
        // candidate's own length wins over it.
        Ok(
            match overrides
                .get(path)
                .filter(|choice| matches!(choice, Choice::Elements(_)))
                .or_else(|| self.fixed.get(path))
            {
                Some(Choice::Elements(held)) => Node::Seq(vec![element; *held]),
                _ => Node::Seq(Vec::new()),
            },
        )
    }

    /// The elements of a list a `distinct` reads ([`Choice::Keyed`]): `first`, then each further one
    /// built at its own position and the next [`Distinction`] — a `String` from its path, every
    /// other primitive and an enum from the distinction — so the keys differ wherever the key's type
    /// has enough values; a finite one that has not is left to the evaluator to call a duplicate.
    /// With a repeat, the last element takes element 0's key, spelled as another instant where it is
    /// one, and keeps every other member it was built with: a nonadjacent duplicate that only the
    /// key makes one.
    fn keyed(
        &mut self,
        of: &ResolvedTypeRef,
        path: &FactPath,
        first: Node,
        keyed: &Keyed,
        depth: usize,
    ) -> Result<Vec<Node>, WitnessGap> {
        let mut elements = vec![first];
        for ordinal in 1..keyed.held {
            let mut further = self.copy();
            further.distinction = Distinction::further(self.distinction.get() + ordinal);
            elements.push(further.value(
                of,
                &path.child(&ordinal.to_string()),
                &BTreeMap::new(),
                depth + 1,
                false,
            )?);
        }
        if let (Some(repeat), [first, .., last]) = (&keyed.repeat, elements.as_mut_slice()) {
            if let Some(key) = member_at(first, &repeat.member).cloned() {
                let key = if repeat.instant {
                    respelled(&key).unwrap_or(key)
                } else {
                    key
                };
                if let Some(slot) = member_at_mut(last, &repeat.member) {
                    *slot = key;
                }
            }
        }
        Ok(elements)
    }

    /// One value of `Map<key, of>` at `path`: one entry (beyond10x/ess#196), or as many as a
    /// [`Choice::Elements`] asks for where a guard reads `<path>.count`.
    ///
    /// The key is [`map_key`]; the value is built at `<path>.0`, as a list's element is, and every
    /// further entry holds a copy of it under the key of the next instance. Where no entry can be
    /// built — a `Decimal` or `Binary64` key has no setup spelling, and a value type that refers to
    /// itself has no finite witness — the map is `{}`, as it always was, and nothing the attempt
    /// recorded is kept.
    ///
    /// A map input's example (ess/33) is the value at the plain instance wherever no candidate
    /// chooses the map's size; the entry is still built, so what it records is kept.
    fn map(
        &mut self,
        type_ref: &ResolvedTypeRef,
        path: &FactPath,
        overrides: &BTreeMap<FactPath, Choice>,
        depth: usize,
        record: bool,
    ) -> Node {
        let built = self.map_entries(type_ref, path, overrides, depth, record);
        match (overrides.get(path), self.examples.get(path)) {
            (None, Some(example)) => example.clone(),
            _ => built,
        }
    }

    /// [`map`](Self::map) without the example.
    fn map_entries(
        &mut self,
        type_ref: &ResolvedTypeRef,
        path: &FactPath,
        overrides: &BTreeMap<FactPath, Choice>,
        depth: usize,
        record: bool,
    ) -> Node {
        let ResolvedTypeRef::Map { key, value: of } = type_ref else {
            unreachable!("called for a map only");
        };
        let key = *key;
        let Some(first) = map_key(key, path, self.distinction) else {
            return Node::Map(BTreeMap::new());
        };
        let Some(value) = self.entry(of, path, overrides, depth, record) else {
            return Node::Map(BTreeMap::new());
        };
        if record && self.maps.insert(path.clone()) {
            self.note(|| Undo::Map(path.clone()));
        }
        let held = match overrides.get(path) {
            Some(Choice::Elements(held)) => *held,
            _ => 1,
        };
        let mut entries = BTreeMap::new();
        if held > 0 {
            entries.insert(first, value.clone());
        }
        for ordinal in 1..held {
            let at = Distinction(self.distinction.get().saturating_add(ordinal));
            if let Some(spelling) = map_key(key, path, at) {
                entries.insert(spelling, value.clone());
            }
        }
        Node::Map(entries)
    }

    /// One value of `type_ref`, at `path`.
    ///
    /// `record` is false inside a union, where no fact path reaches — so nothing there is offered
    /// to a candidate ladder that could not change a decision anyway.
    fn value(
        &mut self,
        type_ref: &ResolvedTypeRef,
        path: &FactPath,
        overrides: &BTreeMap<FactPath, Choice>,
        depth: usize,
        record: bool,
    ) -> Result<Node, WitnessGap> {
        if depth > MAX_TYPE_DEPTH {
            return Err(WitnessGap {
                path: path.to_string(),
                type_ref: type_ref.to_string(),
                reason: "refers to itself, so it has no finite value to send",
            });
        }
        let chosen = |base: Node| match overrides.get(path) {
            Some(Choice::Value(value)) => value.clone(),
            _ => base,
        };
        match type_ref {
            // Transparent, exactly as the flattener reads them: neither an optional nor a newtype
            // has a segment of its own, so the path does not grow. The base fills an optional;
            // leaving one out is a candidate's choice, made by `member`.
            ResolvedTypeRef::Optional { of } => {
                self.optional_depth += 1;
                let built = self.value(of, path, overrides, depth + 1, record);
                self.optional_depth -= 1;
                built
            }
            ResolvedTypeRef::List { of } => self.list(of, path, overrides, depth, record),
            ResolvedTypeRef::Map { .. } => Ok(self.map(type_ref, path, overrides, depth, record)),
            ResolvedTypeRef::Primitive { name } => Ok(chosen(self.primitive(*name, path, record))),
            ResolvedTypeRef::Declared { name } => {
                // Every declared type on the way down is known, so a map whose value reaches one
                // is witnessed `{}` at once (beyond10x/ess#196) rather than at the depth limit.
                let declared = self.ir.named_type(name).name.to_string();
                self.building.push(declared);
                let built = self.declared(type_ref, path, overrides, depth, record);
                self.building.pop();
                built
            }
        }
    }

    /// A tagged union's witness: the variant a unit union's distinction names, or its first label.
    fn union_value(
        &mut self,
        type_ref: &ResolvedTypeRef,
        tag: &str,
        variants: &BTreeMap<String, Option<ResolvedTypeRef>>,
        path: &FactPath,
        overrides: &BTreeMap<FactPath, Choice>,
        depth: usize,
    ) -> Result<Node, WitnessGap> {
        let content = union_content_key(tag);
        let labelled: Vec<_> = variants.iter().collect();
        if labelled.is_empty() {
            return Ok(Node::Map(BTreeMap::new()));
        }
        // A union with no unit variant keeps its one witness, its first label. One with a
        // unit variant (ess/22) starts at the label this instance's distinction names, so
        // further instances witness every variant, and takes the first from there that
        // builds; a unit variant, the tag alone, always does — so a union admitted
        // because of it is witnessed whatever the order of its labels.
        let (start, tries) = if variants.values().any(Option::is_none) {
            (self.distinction.get() % labelled.len(), labelled.len())
        } else {
            (0, 1)
        };
        let mut failed = None;
        for nth in 0..tries {
            let (label, variant) = labelled[(start + nth) % labelled.len()];
            let tagged = (tag.to_owned(), Node::Text(label.clone()));
            let Some(variant) = variant else {
                return Ok(Node::Map(BTreeMap::from([tagged])));
            };
            // A payload that leads back to a type being built would nest to the depth
            // limit; where a unit variant ends the recursion, it is skipped for one that
            // does.
            if tries > 1 && reaches(self.ir, variant, &self.building) {
                continue;
            }
            match self.value(variant, path, overrides, depth + 1, false) {
                Ok(inner) => {
                    return Ok(Node::Map(BTreeMap::from([
                        tagged,
                        (content.to_owned(), inner),
                    ])))
                }
                Err(gap) => {
                    failed.get_or_insert(gap);
                }
            }
        }
        Err(failed.unwrap_or_else(|| WitnessGap {
            path: path.to_string(),
            type_ref: type_ref.to_string(),
            reason: "refers to itself, so it has no finite value to send",
        }))
    }

    /// One value of the declared type `type_ref`, at `path`: [`value`](Self::value)'s arm for it.
    fn declared(
        &mut self,
        type_ref: &ResolvedTypeRef,
        path: &FactPath,
        overrides: &BTreeMap<FactPath, Choice>,
        depth: usize,
        record: bool,
    ) -> Result<Node, WitnessGap> {
        let ResolvedTypeRef::Declared { name } = type_ref else {
            unreachable!("called for a declared type only");
        };
        let chosen = |base: Node| match overrides.get(path) {
            Some(Choice::Value(value)) => value.clone(),
            _ => base,
        };
        // Read through the IR reference rather than through `self`, so what comes back
        // lives as long as the IR and the recursive calls below can still borrow `self`.
        let ir = self.ir;
        match &ir.named_type(name).body {
            ResolvedBody::Newtype { of, invariants, .. } => {
                // The outermost newtype of a chain sees every layer below it, so its
                // answer is the effective one and an inner layer never replaces it.
                if !self.alphabets.contains_key(path) {
                    if let Some(alphabet) = chain_alphabet(ir, type_ref) {
                        self.alphabets.insert(path.clone(), alphabet);
                        self.note(|| Undo::Alphabet(path.clone()));
                    }
                }
                if !self.prefixes.contains_key(path) {
                    if let Some(prefix) = chain_prefix(ir, type_ref) {
                        self.prefixes.insert(path.clone(), prefix);
                        self.note(|| Undo::Prefix(path.clone()));
                    }
                }
                if record {
                    if self.attempts > 0 {
                        let prior = self.invariants.get(path).cloned();
                        self.journal.push(Undo::Invariants(path.clone(), prior));
                    }
                    let recorded = self.invariants.entry(path.clone()).or_default();
                    for invariant in invariants {
                        if !recorded.contains(&invariant.predicate) {
                            recorded.push(invariant.predicate.clone());
                        }
                    }
                }
                self.value(of, path, overrides, depth + 1, record)
            }
            ResolvedBody::Enum { variants } => {
                // The variants cycle, so a closed set of two names distinguishes two
                // instances and no more — which is the type's answer, not a shortfall here.
                let variant = if variants.is_empty() {
                    String::new()
                } else {
                    variants[self.distinction.get() % variants.len()]
                        .name()
                        .to_owned()
                };
                let own = self
                    .examples
                    .get(path)
                    .cloned()
                    .unwrap_or(Node::Text(variant));
                let base = self.repaired(path, own, record);
                if record {
                    let prior = self.leaves.insert(
                        path.clone(),
                        (
                            Leaf::Enum {
                                variants: variants
                                    .iter()
                                    .map(|variant| variant.name().to_owned())
                                    .collect(),
                            },
                            base.clone(),
                        ),
                    );
                    self.note(|| Undo::Leaf(path.clone(), prior));
                }
                Ok(chosen(base))
            }
            ResolvedBody::Union { tag, variants } => {
                self.union_value(type_ref, tag, variants, path, overrides, depth)
            }
            ResolvedBody::Struct { fields, invariants } => {
                if record {
                    for invariant in invariants {
                        let moved = remapped(
                            &invariant.predicate,
                            &|read: &FactPath| Some(joined(path, read)),
                            &[],
                        );
                        if !self.struct_invariants.contains(&moved) {
                            self.struct_invariants.push(moved);
                            self.note(|| Undo::StructInvariant);
                        }
                    }
                }
                self.struct_value(fields, path, overrides, depth, record)
            }
        }
    }

    /// One value of a struct declaring `fields`, at `path`.
    ///
    /// A struct's example (ess/33) is the base through its members: each declared one it names is
    /// that member's example, so a guard reading it keeps its ladder, an `Optional` one it leaves
    /// out is left out, and each undeclared one is carried as written.
    fn struct_value(
        &mut self,
        fields: &[ess_compiler::ir::ResolvedField],
        path: &FactPath,
        overrides: &BTreeMap<FactPath, Choice>,
        depth: usize,
        record: bool,
    ) -> Result<Node, WitnessGap> {
        let example = self.examples.get(path).and_then(Node::as_map).cloned();
        if let Some(example) = &example {
            for field in fields {
                let child = path.child(&field.name);
                match example.get(&field.name) {
                    Some(member) => {
                        if !self.examples.contains_key(&child) {
                            self.note(|| Undo::Example(child.clone(), None));
                            self.examples.insert(child, member.clone());
                        }
                    }
                    None => {
                        if !self.left_out.contains(&child) {
                            self.note(|| Undo::LeftOut(child.clone()));
                            self.left_out.insert(child);
                        }
                    }
                }
            }
        }
        let mut value = BTreeMap::new();
        for field in fields {
            let child = path.child(&field.name);
            if let Some(inner) =
                self.member(&field.type_ref, &child, overrides, depth + 1, record)?
            {
                value.insert(field.name.clone(), inner);
            }
        }
        for (member, written) in example.into_iter().flatten() {
            if !fields.iter().any(|field| field.name == member) {
                value.insert(member, written);
            }
        }
        Ok(Node::Map(value))
    }
}

impl Leaf {
    /// What a candidate may vary a primitive to.
    fn of_primitive(primitive: Primitive) -> Self {
        match primitive {
            Primitive::Boolean => Self::Bool,
            Primitive::Integer => Self::Number { integral: true },
            Primitive::Decimal | Primitive::Binary64 => Self::Number { integral: false },
            Primitive::Timestamp => Self::Timestamp,
            Primitive::Json => Self::Json,
            Primitive::String | Primitive::Duration | Primitive::Uuid | Primitive::Bytes => {
                Self::Text
            }
        }
    }
}

/// The base value of one primitive, at one path, for one instance.
///
/// At [`Distinction::PLAIN`] every value is the constant or the path this module documents. Further
/// instances move each value inside its own declared type — a whole day for a `Timestamp`, a whole
/// second for a `Duration`, a suffix for a `String` — so a target that parses the plain witness
/// parses this one too. A `Boolean` is the exception the type imposes rather than a choice here: it
/// has two values, and beyond the second instance it repeats.
fn primitive_value(primitive: Primitive, path: &FactPath, distinction: Distinction) -> Node {
    let nth = distinction.get();
    // The same ordinal, in the width the two numeric types can carry exactly. A scenario arranges
    // one further instance per row a declared order needs, so `nth` is a small count and the
    // saturation below is unreachable; it is written rather than cast because a witness that
    // silently rounded would be two instances nothing could tell apart.
    let ordinal = u32::try_from(nth).unwrap_or(u32::MAX);
    match primitive {
        // Half past the ordinal: a finite binary64 no integer spells, exact in every runner below
        // 2^53 (story:a-binary64-value-round-trips-through-a-conformance-suite).
        Primitive::Binary64 => Node::Number(number(BASE_NUMBER + f64::from(ordinal) + 0.5)),
        Primitive::Boolean => Node::Bool(BASE_BOOL != (nth % 2 == 1)),
        Primitive::Integer | Primitive::Decimal => {
            Node::Number(number(BASE_NUMBER + f64::from(ordinal)))
        }
        // A whole day apart, and inside one month, so every instance carries a date that exists.
        Primitive::Timestamp => Node::Text(format!(
            "{BASE_TIMESTAMP_MONTH}-{:02}T00:00:00Z",
            1 + nth % DISTINGUISHABLE_DAYS
        )),
        Primitive::Duration => Node::Text(format!("PT{}S", BASE_DURATION_SECONDS + nth)),
        Primitive::Bytes => Node::Text(base64_byte(
            BASE_BYTE.wrapping_add(ordinal.to_le_bytes()[0]),
        )),
        Primitive::Uuid => Node::Text(uuid(path, distinction)),
        // The path itself, so two fields of one type never carry one value — see rule 2. The suffix
        // is what keeps two *instances* apart, and it is a suffix rather than a prefix so the field
        // a value came from is still the first thing a reader of a failing diagnostic sees.
        Primitive::String if nth == 0 => Node::Text(path.to_string()),
        Primitive::String => Node::Text(format!("{path}-{nth}")),
        // A small object (beyond10x/ess#138), keyed and valued by the path as a text witness is, so
        // two `Json` fields — and two instances — never carry one value, and a payload that copies
        // it is held to the whole structure rather than to a scalar.
        Primitive::Json => Node::Map(std::collections::BTreeMap::from([(
            path.to_string(),
            Node::Text(if nth == 0 {
                path.to_string()
            } else {
                format!("{path}-{nth}")
            }),
        )])),
    }
}

/// Whether [`primitive_value`] takes `primitive`'s witness from the instance alone, with enough
/// values that a leaf inside an `Optional` can be kept [`apart`] from the required ones.
///
/// `String`, `Uuid` and `Json` are built from the path already (rule 2); a `Boolean` has two
/// values, too few to keep anything apart.
fn has_apart(primitive: Primitive) -> bool {
    matches!(
        primitive,
        Primitive::Timestamp
            | Primitive::Integer
            | Primitive::Decimal
            | Primitive::Binary64
            | Primitive::Duration
            | Primitive::Bytes
    )
}

/// The minutes past midnight the `ordinal`th optional `Timestamp` leaf of an input lands on.
///
/// `(1 + ordinal) × 61` modulo a day: 61 is coprime with the 1440 minutes of a day, so the first
/// 1439 such leaves take distinct times, none of them the midnight every required leaf takes.
const APART_MINUTES: usize = 61;

/// The distance between the required leaves' number and the `ordinal`th optional one's.
const APART_NUMBER: f64 = 100.0;

/// The base of a primitive leaf inside an `Optional`, the `ordinal`th such leaf of its input
/// (beyond10x/ess#546, `docs/design/unread-optional-inputs.md`).
///
/// [`primitive_value`] gives every `Timestamp`, number, `Duration` and `Bytes` leaf of one
/// instance one value, so an optional deadline beside a required queue instant was sent equal to
/// it — a relation no specification stated. Here the leaf takes the same instance's value moved
/// by its ordinal, never onto a required leaf's and never onto another optional leaf's: a
/// `Timestamp` to a time past midnight on the same day, a number up by a hundred per ordinal, a
/// `Duration` up by 61 seconds per ordinal and a `Bytes` up by one byte.
fn apart(primitive: Primitive, distinction: Distinction, ordinal: usize) -> Node {
    let nth = distinction.get();
    let step = ordinal.saturating_add(1);
    match primitive {
        Primitive::Timestamp => {
            let minutes = step.wrapping_mul(APART_MINUTES) % (24 * 60);
            Node::Text(format!(
                "{BASE_TIMESTAMP_MONTH}-{:02}T{:02}:{:02}:00Z",
                1 + nth % DISTINGUISHABLE_DAYS,
                minutes / 60,
                minutes % 60
            ))
        }
        Primitive::Integer | Primitive::Decimal => {
            let ordinal = f64::from(u32::try_from(nth).unwrap_or(u32::MAX));
            let step = f64::from(u32::try_from(step).unwrap_or(u32::MAX));
            Node::Number(number(BASE_NUMBER + ordinal + APART_NUMBER * step))
        }
        Primitive::Binary64 => {
            let ordinal = f64::from(u32::try_from(nth).unwrap_or(u32::MAX));
            let step = f64::from(u32::try_from(step).unwrap_or(u32::MAX));
            Node::Number(number(BASE_NUMBER + ordinal + APART_NUMBER * step + 0.5))
        }
        Primitive::Duration => Node::Text(format!(
            "PT{}S",
            BASE_DURATION_SECONDS
                .saturating_add(nth)
                .saturating_add(step.saturating_mul(APART_MINUTES))
        )),
        Primitive::Bytes => Node::Text(base64_byte(
            BASE_BYTE
                .wrapping_add(nth.to_le_bytes()[0])
                .wrapping_add(step.to_le_bytes()[0]),
        )),
        _ => unreachable!("called only where `has_apart` holds"),
    }
}

/// Whether a value of `type_ref` reaches one of the declared types in `building`: a type that
/// refers to itself through a map or a copied list, which is witnessed empty there rather than
/// nested to the depth limit (beyond10x/ess#196).
fn reaches(ir: &EssIr, type_ref: &ResolvedTypeRef, building: &[String]) -> bool {
    fn walk(
        ir: &EssIr,
        type_ref: &ResolvedTypeRef,
        building: &[String],
        seen: &mut BTreeSet<String>,
    ) -> bool {
        match type_ref {
            ResolvedTypeRef::Primitive { .. } => false,
            ResolvedTypeRef::Optional { of } | ResolvedTypeRef::List { of } => {
                walk(ir, of, building, seen)
            }
            ResolvedTypeRef::Map { value, .. } => walk(ir, value, building, seen),
            ResolvedTypeRef::Declared { name } => {
                let declared = ir.named_type(name);
                let spelled = declared.name.to_string();
                if building.contains(&spelled) {
                    return true;
                }
                if !seen.insert(spelled) {
                    return false;
                }
                match &declared.body {
                    ResolvedBody::Newtype { of, .. } => walk(ir, of, building, seen),
                    ResolvedBody::Enum { .. } => false,
                    ResolvedBody::Union { variants, .. } => variants
                        .values()
                        .flatten()
                        .any(|variant| walk(ir, variant, building, seen)),
                    ResolvedBody::Struct { fields, .. } => fields
                        .iter()
                        .any(|field| walk(ir, &field.type_ref, building, seen)),
                }
            }
        }
    }
    !building.is_empty() && walk(ir, type_ref, building, &mut BTreeSet::new())
}

/// Whether the base value of `type_ref` would build one of the declared types in `building`
/// again: the builder's own choices, followed — every member filled, a union's first variant,
/// and no list or map, whose base is empty or [`reaches`]'s to bound.
///
/// Such a value has no end, so where this holds for an `Optional` member, leaving it out is the
/// only finite base. A model where it holds was refused at the depth limit before this rule, so
/// no witness that was built before changes.
fn rebuilds(ir: &EssIr, type_ref: &ResolvedTypeRef, building: &[String]) -> bool {
    fn walk(
        ir: &EssIr,
        type_ref: &ResolvedTypeRef,
        building: &[String],
        seen: &mut BTreeSet<String>,
    ) -> bool {
        match type_ref {
            ResolvedTypeRef::Primitive { .. }
            | ResolvedTypeRef::List { .. }
            | ResolvedTypeRef::Map { .. } => false,
            ResolvedTypeRef::Optional { of } => walk(ir, of, building, seen),
            ResolvedTypeRef::Declared { name } => {
                let declared = ir.named_type(name);
                let spelled = declared.name.to_string();
                if building.contains(&spelled) {
                    return true;
                }
                if !seen.insert(spelled) {
                    return false;
                }
                match &declared.body {
                    ResolvedBody::Newtype { of, .. } => walk(ir, of, building, seen),
                    ResolvedBody::Enum { .. } => false,
                    // A unit variant (ess/22, beyond10x/ess#418) always builds, so such a union never
                    // rebuilds; otherwise its witness is its first variant.
                    ResolvedBody::Union { variants, .. } => {
                        !variants.values().any(Option::is_none)
                            && variants
                                .values()
                                .next()
                                .and_then(Option::as_ref)
                                .is_some_and(|variant| walk(ir, variant, building, seen))
                    }
                    ResolvedBody::Struct { fields, .. } => fields
                        .iter()
                        .any(|field| walk(ir, &field.type_ref, building, seen)),
                }
            }
        }
    }
    !building.is_empty() && walk(ir, type_ref, building, &mut BTreeSet::new())
}

/// Every input path a branch copies whole into an event payload or a stored field: `input.<x>`,
/// and `{input: x, else: …}`, at any depth of a struct-valued target.
fn copied_inputs(command: &ResolvedCommand) -> BTreeSet<FactPath> {
    use ess_compiler::ir::{ResolvedPayloadField, ResolvedPayloadValue};
    fn walk(fields: &[ResolvedPayloadField], found: &mut BTreeSet<FactPath>) {
        for field in fields {
            match &field.value {
                ResolvedPayloadValue::InputField { field, .. }
                | ResolvedPayloadValue::InputOrGenerated { field, .. } => {
                    if let Ok(path) = FactPath::new(field) {
                        found.insert(path);
                    }
                }
                ResolvedPayloadValue::Struct { fields } => walk(fields, found),
                _ => {}
            }
        }
    }
    let mut found = BTreeSet::new();
    for outcome in &command.outcomes {
        for payload in &outcome.payload {
            walk(&payload.fields, &mut found);
        }
        walk(&outcome.sets, &mut found);
        for affect in &outcome.affects {
            walk(&affect.sets, &mut found);
        }
    }
    found
}

/// The key of a map's witness entry: the key primitive's own witness at the map's path and
/// instance (rules 2 and 5), in the spelling a setup key is read by — `true`, `1`, the text itself —
/// or `None` where the primitive has no setup spelling.
///
/// Held to the same reader the flattener admits a key by, so a key it builds is never refused.
fn map_key(key: Primitive, path: &FactPath, distinction: Distinction) -> Option<String> {
    if matches!(
        key,
        Primitive::Binary64 | Primitive::Json | Primitive::Decimal
    ) {
        return None;
    }
    let spelling = match primitive_value(key, path, distinction) {
        Node::Text(text) => text,
        Node::Bool(flag) => flag.to_string(),
        Node::Number(number) => number.as_i64()?.to_string(),
        _ => return None,
    };
    crate::input::setup_map_key(key, &spelling)
        .is_ok()
        .then_some(spelling)
}

/// One byte, base64. [`BASE_BYTE`] encodes as `AA==`.
fn base64_byte(value: u8) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let high = char::from(ALPHABET[usize::from(value >> 2)]);
    let low = char::from(ALPHABET[usize::from((value & 0b11) << 4)]);
    format!("{high}{low}==")
}

/// A number that is known to be finite.
fn number(value: f64) -> Number {
    Number::new(value).unwrap_or_else(|error| panic!("a witness is a finite number: {error}"))
}

/// A syntactically well-formed UUID, derived from the path it sits at and the instance it is for.
///
/// Derived rather than fixed so two `Uuid` fields of one input differ, and derived by hashing rather
/// than counting so inserting a field renumbers nothing. Version 4 and the standard variant, because
/// a target that parses it should not have to accept a shape no generator would produce.
///
/// It identifies nothing, and synthesis never asks it to: an outcome that needs an instance that
/// already exists is refused before a witness is built.
fn uuid(path: &FactPath, distinction: Distinction) -> String {
    let seed = match distinction.get() {
        0 => path.to_string(),
        nth => format!("{path}#{nth}"),
    };
    let digest = fnv1a(seed.as_bytes()) & 0xffff_ffff_ffff;
    format!("00000000-0000-4000-8000-{digest:012x}")
}

/// The [`uuid`] builder seeded with a text of the caller's choosing rather than a fact path.
///
/// An aggregate view's scoped group values are `uuid("<view>/<group>")` for a `Uuid` key
/// (`docs/design/aggregate-views.md`, "Scoping"), so the digest is the same 48-bit FNV-1a spread.
pub(crate) fn uuid_of(seed: &str) -> String {
    let digest = fnv1a(seed.as_bytes()) & 0xffff_ffff_ffff;
    format!("00000000-0000-4000-8000-{digest:012x}")
}

/// FNV-1a, 64-bit.
///
/// Written out rather than taken as a dependency: `ess-gen` has `sha2` for a provenance digest that
/// is published and compared, and this is neither — it is a way to spread twelve hexadecimal digits
/// over the fields of one command, deterministically and with no clock. Twelve lines against a
/// crate in every downstream lockfile is the trade this repository already records making.
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    use ess_primitives::facts::FactValue;

    fn path(value: &str) -> FactPath {
        FactPath::new(value).expect("a valid fact path")
    }

    #[test]
    fn a_text_witness_is_its_own_path_so_two_fields_of_one_type_never_agree() {
        // The property `examples/oracle-fixture/` exists for: `contact` and `alternate_contact` are
        // both `oracle.order.Email`, so a binding that maps the wrong one is only detectable if the
        // two carry different values.
        let contact = primitive_value(Primitive::String, &path("contact"), Distinction::PLAIN);
        let alternate = primitive_value(
            Primitive::String,
            &path("alternate_contact"),
            Distinction::PLAIN,
        );

        assert_eq!(contact, Node::Text("contact".to_owned()));
        assert_ne!(
            contact, alternate,
            "a constant witness would make a swapped mapping invisible"
        );
    }

    #[test]
    fn two_uuid_witnesses_differ_and_neither_moves_when_a_third_field_appears() {
        let first = primitive_value(Primitive::Uuid, &path("invoice_id"), Distinction::PLAIN);
        let second = primitive_value(Primitive::Uuid, &path("order_id"), Distinction::PLAIN);

        assert_ne!(first, second, "two ids of one input must not collide");
        assert_eq!(
            first,
            primitive_value(Primitive::Uuid, &path("invoice_id"), Distinction::PLAIN),
            "a witness derived from a counter would move when a field is inserted before it"
        );
        let Node::Text(rendered) = first else {
            panic!("a uuid witness is text")
        };
        assert_eq!(rendered.len(), 36, "{rendered} is not uuid-shaped");
        assert_eq!(
            rendered.chars().nth(14),
            Some('4'),
            "the version nibble is 4: {rendered}"
        );
    }

    #[test]
    fn the_alternatives_for_a_number_are_the_guards_own_literals_either_side() {
        let alternatives = alternatives(
            &Leaf::Number { integral: false },
            &Node::Number(number(BASE_NUMBER)),
            &[FactValue::number(0.0).expect("finite")],
            false,
        );

        assert_eq!(
            alternatives,
            vec![Node::Number(number(0.0)), Node::Number(number(-1.0))],
            "the literal, then either side of it, with `0 + 1` dropped as the base value"
        );
        assert!(
            !alternatives.contains(&Node::Number(number(BASE_NUMBER))),
            "the base value is the first candidate, so repeating it wastes a try"
        );
    }

    #[test]
    fn an_integer_leaf_is_never_offered_a_fractional_candidate() {
        // The flattener refuses `1.5` for an `Integer` rather than rounding it, so a candidate that
        // carried one would be rejected as misshapen before any guard was decided.
        let literal = FactValue::number(0.5).expect("finite");
        let literals = std::slice::from_ref(&literal);
        let base = Node::Number(number(BASE_NUMBER));
        let integral = alternatives(&Leaf::Number { integral: true }, &base, literals, false);
        let decimal = alternatives(&Leaf::Number { integral: false }, &base, literals, false);

        assert_eq!(
            integral,
            vec![Node::Number(number(0.0)), Node::Number(number(-1.0))],
            "only the two whole numbers survive"
        );
        assert!(
            decimal.contains(&Node::Number(number(0.5))),
            "and the fixture's literal is a candidate where the type allows it: {decimal:?}"
        );
    }

    #[test]
    fn an_ordered_timestamp_is_tried_either_side_of_each_instant() {
        let base = Node::Text("2020-01-01T00:00:00Z".to_owned());
        let literal = FactValue::text("2020-06-01T12:00:00+01:00");
        let text = |value: &str| Node::Text(value.to_owned());
        assert_eq!(
            alternatives(
                &Leaf::Timestamp,
                &base,
                std::slice::from_ref(&literal),
                true
            ),
            vec![
                text("2020-06-01T12:00:00+01:00"),
                text("2020-06-01T11:00:01Z"),
                text("2020-06-01T10:59:59Z"),
                text("2020-01-02T00:00:00Z"),
                text("2019-12-31T00:00:00Z"),
            ]
        );
        assert_eq!(
            alternatives(
                &Leaf::Timestamp,
                &base,
                std::slice::from_ref(&literal),
                false
            ),
            vec![text("2020-06-01T12:00:00+01:00")],
            "a Timestamp only compared for equality keeps the literal-only ladder"
        );
    }

    #[test]
    fn an_enum_offers_every_variant_it_declares_and_the_first_one_only_once() {
        let alternatives = alternatives(
            &Leaf::Enum {
                variants: vec!["Email".to_owned(), "Post".to_owned(), "Portal".to_owned()],
            },
            &Node::Text("Email".to_owned()),
            &[],
            false,
        );

        assert_eq!(
            alternatives,
            vec![
                Node::Text("Post".to_owned()),
                Node::Text("Portal".to_owned())
            ],
            "`Email` is the base value, so the ladder holds the other two"
        );
    }

    #[test]
    fn the_count_cap_is_one_number_in_both_widths() {
        assert_eq!(
            MAX_COUNT_WITNESS,
            usize::try_from(MAX_COUNT_WITNESS_U32).expect("fits")
        );
    }

    #[test]
    fn the_candidate_count_is_bounded_however_many_fields_a_guard_reads() {
        let ladder = (
            path("a"),
            vec![Node::Bool(false), Node::Bool(true), Node::Null],
        );
        let many: Vec<(FactPath, Vec<Node>)> = (0..40).map(|_| ladder.clone()).collect();

        assert_eq!(
            combinations(&many),
            MAX_CANDIDATES,
            "4^40 must saturate rather than overflow or be enumerated"
        );
        assert_eq!(
            combinations::<Node>(&[]),
            1,
            "one base witness and nothing else"
        );
    }

    /// The string operator `op` of `path` against `literal`.
    fn matched(at: &str, op: TextOp, literal: &str) -> Predicate {
        Predicate::TextMatch {
            path: path(at),
            op,
            value: TextOperand::Literal(FactValue::Text(literal.to_owned())),
        }
    }

    fn not(predicate: Predicate) -> Predicate {
        Predicate::Not(Box::new(predicate))
    }

    fn equals(at: &str, literal: &str) -> Predicate {
        Predicate::Compare {
            left: Operand::Fact(path(at)),
            op: CompareOp::Eq,
            right: Operand::Literal(FactValue::Text(literal.to_owned())),
            kind: ess_primitives::predicate::CompareKind::Value,
        }
    }

    #[test]
    fn a_goal_whose_text_literals_imply_a_refuted_one_is_unsatisfiable() {
        use TextOp::{Contains, EndsWith, StartsWith};
        let empty = [
            // The adversary's goal: `starts_with "AB"` implies `starts_with "A"`.
            vec![
                not(matched("sku", StartsWith, "A")),
                matched("sku", StartsWith, "AB"),
                matched("sku", EndsWith, "0"),
            ],
            vec![
                not(matched("sku", EndsWith, "0")),
                matched("sku", EndsWith, "10"),
            ],
            vec![
                not(matched("sku", Contains, "B")),
                matched("sku", StartsWith, "AB"),
            ],
            vec![
                not(matched("sku", Contains, "B")),
                matched("sku", Contains, "ABC"),
            ],
            vec![equals("sku", "AB"), not(matched("sku", StartsWith, "A"))],
            vec![equals("sku", "AB"), matched("sku", Contains, "Z")],
            vec![
                not(Predicate::Any(vec![matched("sku", StartsWith, "A")])),
                matched("sku", StartsWith, "AB"),
            ],
        ];
        for goal in empty {
            let goal = Predicate::All(goal);
            assert!(unsatisfiable(&goal), "{goal}");
        }
    }

    /// Each of these is satisfiable, so it must never be read as empty: a refusal for an
    /// unwitnessed child still fires where the bounded search misses it.
    #[test]
    fn a_satisfiable_goal_is_never_read_as_unsatisfiable() {
        use TextOp::{Contains, EndsWith, StartsWith};
        let satisfiable = [
            // `A0` holds `starts_with "A"` and not `starts_with "AB"`.
            vec![
                not(matched("sku", StartsWith, "AB")),
                matched("sku", StartsWith, "A"),
            ],
            // `XAB` ends with `AB` and does not start with `A`: different operators.
            vec![
                not(matched("sku", StartsWith, "A")),
                matched("sku", EndsWith, "AB"),
            ],
            vec![
                not(matched("sku", Contains, "B")),
                matched("sku", StartsWith, "A"),
            ],
            // Different paths.
            vec![
                not(matched("code", StartsWith, "A")),
                matched("sku", StartsWith, "AB"),
            ],
            // Under `any`, the refuted literal need not hold.
            vec![
                Predicate::Any(vec![
                    not(matched("sku", StartsWith, "A")),
                    matched("code", StartsWith, "C"),
                ]),
                matched("sku", StartsWith, "AB"),
            ],
            vec![equals("sku", "AB"), matched("sku", StartsWith, "A")],
            // A declared `Timestamp` compares by the instant, so the spelling decides nothing.
            vec![
                equals("at", "2026-01-01T00:00:00Z"),
                not(matched("at", StartsWith, "2026")),
            ],
        ];
        for goal in satisfiable {
            let goal = Predicate::All(goal);
            assert!(!unsatisfiable(&goal), "{goal}");
        }
    }

    /// A copied list of `Pair`s: an element writes an optional leaf (numbered apart), a text leaf
    /// and a nested struct's leaf before it reaches the newtype `Deep`, the deepest value.
    const COPIED_PAIRS: &str = r"
format: ess/32
system: demo
version: v1
domain: demo.depot
types:
  - {name: demo.depot.Deep, kind: newtype, of: String}
  - name: demo.depot.Inner
    kind: struct
    fields:
      - {name: c, type: Integer}
      - {name: d, type: demo.depot.Deep}
  - name: demo.depot.Pair
    kind: struct
    fields:
      - {name: w, type: Optional<Integer>}
      - {name: a, type: String}
      - {name: b, type: demo.depot.Inner}
errors:
  - {name: demo.depot.TooLarge, summary: Too large., fields: []}
entities:
  - name: demo.depot.Box
    identity: {name: box_id, type: Uuid}
    fields:
      - {name: pairs, type: 'List<demo.depot.Pair>'}
    lifecycle: {initial: Open, states: [Open], terminal: [Open]}
events:
  - name: demo.depot.Packed
    fields: [{name: box_id, type: Uuid}]
actors:
  - {name: demo.depot.Clerk, may: [demo.depot.Pack]}
commands:
  - name: demo.depot.Pack
    input:
      - {name: pairs, type: 'List<demo.depot.Pair>'}
      - {name: flag, type: Integer}
    outcomes:
      - name: too-large
        when: input.flag > 5
        error: demo.depot.TooLarge
      - name: packed
        creates: demo.depot.Box
        instance: box_id
        emits: [demo.depot.Packed]
        payload:
          demo.depot.Packed: {box_id: {generated: true}}
        sets: {pairs: input.pairs}
";

    #[test]
    fn a_failed_element_attempt_is_undone_in_place_and_a_kept_one_is_what_a_copy_kept() {
        let raw = ess_domain::spec::RawSpecFile::parse(COPIED_PAIRS).expect("well formed");
        let ir = crate::mutate::compile(
            vec![(ess_domain::system::Source::new("depot.yaml"), raw)],
            &ess_compiler::source::SourceMap::new(),
        )
        .unwrap_or_else(|stillborn| panic!("compiles: {} {}", stillborn.code, stillborn.cause));
        let command = ir
            .commands()
            .get(&ess_domain::name::QualifiedName::new("demo.depot.Pack").expect("a valid name"))
            .expect("declared");
        let ResolvedTypeRef::List { of } = &command.input[0].type_ref else {
            panic!("`pairs` is a list")
        };
        let mut builder = Builder::new(&ir, Distinction::PLAIN, BTreeSet::new(), BTreeMap::new());
        // The base records the copied element at `pairs.0`, so an attempt there overwrites keys.
        builder
            .input(command, &BTreeMap::new())
            .expect("the base builds");
        assert!(builder.leaves.contains_key(&path("pairs.0.a")));
        let none = BTreeMap::new();

        // The attempt writes before it fails: `Deep`'s text lies one level past the limit.
        let fails_at = MAX_TYPE_DEPTH - 3;
        let mut unguarded = builder.clone();
        assert!(unguarded
            .value(of, &path("other.0"), &none, fails_at + 1, true)
            .is_err());
        for written in ["other.0.w", "other.0.a", "other.0.b.c"] {
            assert!(unguarded.leaves.contains_key(&path(written)), "{written}");
        }
        assert!(unguarded.apart_ordinals.contains_key(&path("other.0.w")));
        assert!(unguarded.invariants.contains_key(&path("other.0.b.d")));

        for at in ["other", "pairs"] {
            let before = builder.clone();
            assert_eq!(builder.entry(of, &path(at), &none, fails_at, true), None);
            assert!(
                builder.same_state(&before),
                "a failed attempt at {at} is undone"
            );
            assert!(builder.journal.is_empty());
        }
        let kept = builder.entry(of, &path("other"), &none, fails_at - 1, true);
        assert!(kept.is_some(), "one level less builds");
        assert!(builder.leaves.contains_key(&path("other.0.b.d")));
        assert!(builder.journal.is_empty());
        assert_eq!(builder.attempts, 0);
    }
}
