//! The work the row-set search does for a command reading many selectors
//! (<https://github.com/beyond10x/ess/issues/624>).
//!
//! Since 0.63.0 a command reading several selectors is arranged over every combination of their
//! row counts, four per selector (beyond10x/ess#543). `Promote` below reads twelve: two over the
//! releases its own commands create, and ten over a checkout that is only observed, which no
//! command creates. Tried one by one, each of its row-set branches is 4^12 = 16,777,216
//! combinations, and a downstream specification of this shape took hours to synthesize. Only
//! attempts that cannot stand may be passed over: rows a selector cannot arrange fail every
//! attempt agreeing with it up to that selector, and a branch reading or needing a row no command
//! creates fails every attempt. So the work is bounded by the count of arrangements tried, and the
//! branches are what the full search would make of them.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::num::NonZeroUsize;

use ess_compiler::ir::EssIr;
use ess_compiler::resolve::compile;
use ess_compiler::source::SourceMap;
use ess_conformance::synthesize::{
    row_set_arrangements_tried, row_set_preparations, row_set_preparations_unkept,
    row_set_rows_searched, row_set_selectors_arranged, synthesize, with_jobs, Preparations,
    Synthesis,
};
use ess_domain::spec::{RawSpecFile, Specification};
use ess_domain::system::Source;

/// The flags of the observed checkout `Promote` refuses on, one selector each, beside the
/// selector its label is read through.
const FLAGS: [&str; 9] = [
    "dirty", "detached", "unsigned", "shallow", "locked", "stale", "orphaned", "frozen", "patched",
];

/// What 0.63.0 to 0.66.0 tried for one branch of `Promote`: every combination of four counts for
/// each of its twelve selectors.
const UNPRUNED_PER_BRANCH: u64 = 16_777_216;

/// The most arrangements the whole synthesis of the model may try; 562 when the search was
/// bounded.
const BOUND: u64 = 1_000;

/// The model, with `FLAGS` written in at `FIELDS` (a checkout field each) and `OUTCOMES` (a
/// refusal of `Promote` each, guarded by a selector of its own).
const MODEL: &str = "format: ess/22
system: demo
version: v1
domain: demo.site
summary: Promotes a site's release, reading an observed checkout of the site through many selectors.
types:
  - {name: demo.site.CheckoutId, kind: newtype, of: Uuid}
  - {name: demo.site.ReleaseId, kind: newtype, of: Uuid}
  - {name: demo.site.PromotionId, kind: newtype, of: Uuid}
entities:
  - name: demo.site.Checkout
    identity: {name: checkout_id, type: demo.site.CheckoutId}
    fields:
      - {name: site, type: String}
      - {name: label, type: String}
FIELDS    lifecycle: {initial: Present, states: [Present], terminal: [Present], transitions: []}
  - name: demo.site.Release
    identity: {name: release_id, type: demo.site.ReleaseId}
    fields:
      - {name: site, type: String}
      - {name: live, type: Boolean}
    lifecycle: {initial: Present, states: [Present], terminal: [Present], transitions: []}
  - name: demo.site.Promotion
    identity: {name: promotion_id, type: demo.site.PromotionId}
    fields:
      - {name: site, type: String}
      - {name: label, type: String}
    lifecycle: {initial: Present, states: [Present], terminal: [Present], transitions: []}
errors:
  - {name: demo.site.Refused, summary: The site cannot be promoted., fields: []}
events:
  - name: demo.site.Published
    fields:
      - {name: release_id, type: demo.site.ReleaseId}
  - name: demo.site.Promoted
    fields:
      - {name: promotion_id, type: demo.site.PromotionId}
      - {name: label, type: String}
commands:
  - name: demo.site.Publish
    input:
      - {name: release_id, type: demo.site.ReleaseId}
      - {name: site, type: String}
      - {name: live, type: Boolean}
    outcomes:
      - name: published
        creates: demo.site.Release
        instance: release_id
        sets:
          site: input.site
          live: input.live
        emits: [demo.site.Published]
        payload:
          demo.site.Published: {release_id: input.release_id}
  - name: demo.site.Promote
    input:
      - {name: promotion_id, type: demo.site.PromotionId}
      - {name: site, type: String}
    outcomes:
      - name: unreleased
        when_related:
          entity: demo.site.Release
          where: site == input.site
          exists: false
        error: demo.site.Refused
      - name: already-live
        when_related:
          entity: demo.site.Release
          where: {all: [site == input.site, live == true]}
          exists: true
        error: demo.site.Refused
OUTCOMES      - name: promoted
        creates: demo.site.Promotion
        instance: promotion_id
        sets:
          site: input.site
          label:
            related:
              entity: demo.site.Checkout
              where: site == input.site
              field: label
        emits: [demo.site.Promoted]
        payload:
          demo.site.Promoted:
            promotion_id: input.promotion_id
            label:
              related:
                entity: demo.site.Checkout
                where: site == input.site
                field: label
";

fn model() -> String {
    let mut fields = String::new();
    let mut outcomes = String::new();
    for flag in FLAGS {
        writeln!(fields, "      - {{name: {flag}, type: Boolean}}").expect("written");
        write!(
            outcomes,
            "      - name: {flag}\n        when_related:\n          entity: demo.site.Checkout\n          \
             where: {{all: [site == input.site, {flag} == true]}}\n          exists: true\n        \
             error: demo.site.Refused\n"
        )
        .expect("written");
    }
    MODEL
        .replacen("FIELDS", &fields, 1)
        .replacen("OUTCOMES", &outcomes, 1)
}

fn compiled(text: &str) -> EssIr {
    let raw = RawSpecFile::parse(text).unwrap_or_else(|error| panic!("{error}"));
    let specification = Specification::assemble([(Source::new("site.yaml"), raw)])
        .unwrap_or_else(|errors| panic!("the model validates:\n{errors}\n{text}"));
    compile(&specification, &SourceMap::new())
        .unwrap_or_else(|diagnostics| panic!("the model resolves:\n{diagnostics}"))
}

/// The refusal of `Promote`'s branch `branch`, as it prints.
fn refusal_of(synthesis: &Synthesis, branch: &str) -> Option<String> {
    let named = format!("outcome demo.site.Promote/{branch} has no scenario");
    synthesis
        .refusals
        .iter()
        .map(ToString::to_string)
        .find(|refusal| refusal.contains(&named))
}

#[test]
fn a_command_reading_twelve_selectors_is_synthesized_within_a_bound_on_the_arrangements_tried() {
    let ir = compiled(&model());
    let (synthesis, tried) = row_set_arrangements_tried(|| synthesize(&ir));
    let refusals: Vec<String> = synthesis.refusals.iter().map(ToString::to_string).collect();
    let scenarios: Vec<String> = synthesis
        .suite
        .scenarios
        .keys()
        .map(ToString::to_string)
        .collect();
    assert!(
        tried <= BOUND,
        "{tried} arrangements tried, more than {BOUND}; one branch unpruned tries \
         {UNPRUNED_PER_BRANCH}\nscenarios: {scenarios:#?}\nrefusals: {refusals:#?}"
    );
    // The branches the releases decide stand on rows the search arranges.
    for branch in ["unreleased", "already-live"] {
        let id = format!("demo.site.Promote/outcome/{branch}");
        assert!(
            scenarios.contains(&id),
            "{id} is synthesized: {scenarios:#?}\nrefusals: {refusals:#?}"
        );
    }
    // Every branch reading or needing a checkout, which no command creates, ends where the full
    // search ends: refused by the checkout field no command writes, not cut short.
    for branch in FLAGS.iter().chain(&["promoted"]) {
        let refusal = refusal_of(&synthesis, branch)
            .unwrap_or_else(|| panic!("`{branch}` is refused: {refusals:#?}"));
        assert!(
            refusal.contains(
                "`demo.site.Checkout.site` is `String`, which a filter reads and no \
                 declared command writes"
            ),
            "`{branch}` is refused by the unwritten field: {refusal}"
        );
    }
    assert!(
        refusals
            .iter()
            .all(|refusal| !refusal.contains("than synthesis tries for one branch")),
        "no search is cut: {refusals:#?}"
    );
}

/// `Approve`, refused by a missing order and by `k` row-set guards over the order's lines, one per
/// flag (`line-f1` .. `line-f<k>`), accepting with `approved`: `k` selectors of one entity, every
/// combination of whose counts the search may try.
fn approvals(k: usize) -> String {
    let flags = |line: &dyn Fn(usize) -> String| (1..=k).map(line).collect::<String>();
    format!(
        "format: ess/37
system: shop
version: v1
domain: shop.orders
summary: Orders, their lines, and the approval that reads every line.
types:
  - {{name: shop.orders.OrderId, kind: newtype, of: Uuid}}
  - {{name: shop.orders.LineId, kind: newtype, of: Uuid}}
  - {{name: shop.orders.ApprovalId, kind: newtype, of: Uuid}}
errors:
  - {{name: shop.orders.Refused, summary: Refused., fields: []}}
events:
  - name: shop.orders.Placed
    fields: [{{name: order_id, type: shop.orders.OrderId}}]
  - name: shop.orders.LineAdded
    fields: [{{name: line_id, type: shop.orders.LineId}}]
  - name: shop.orders.Approved
    fields: [{{name: approval_id, type: shop.orders.ApprovalId}}]
entities:
  - name: shop.orders.Order
    identity: {{name: order_id, type: shop.orders.OrderId}}
    fields:
      - {{name: customer, type: String}}
    lifecycle: {{initial: Open, states: [Open], terminal: [Open]}}
  - name: shop.orders.Approval
    identity: {{name: approval_id, type: shop.orders.ApprovalId}}
    fields:
      - {{name: order_id, type: shop.orders.OrderId}}
    lifecycle: {{initial: Done, states: [Done], terminal: [Done]}}
  - name: shop.orders.Line
    identity: {{name: line_id, type: shop.orders.LineId}}
    fields:
      - {{name: order_id, type: shop.orders.OrderId}}
{fields}    relations:
      - {{name: order, kind: references, target: shop.orders.Order, cardinality: one, via: order_id}}
    lifecycle: {{initial: Present, states: [Present], terminal: [Present]}}
commands:
  - name: shop.orders.Place
    input:
      - {{name: order_id, type: shop.orders.OrderId}}
      - {{name: customer, type: String}}
    outcomes:
      - name: placed
        creates: shop.orders.Order
        instance: order_id
        sets: {{customer: input.customer}}
        emits: [shop.orders.Placed]
        payload: {{shop.orders.Placed: {{order_id: input.order_id}}}}
  - name: shop.orders.AddLine
    input:
      - {{name: line_id, type: shop.orders.LineId}}
      - {{name: order_id, type: shop.orders.OrderId}}
{fields}    outcomes:
      - name: no-order
        when_related: {{via: input.order_id, exists: false}}
        error: shop.orders.Refused
      - name: added
        creates: shop.orders.Line
        instance: line_id
        sets:
          order_id: input.order_id
{sets}        emits: [shop.orders.LineAdded]
        payload: {{shop.orders.LineAdded: {{line_id: input.line_id}}}}
  - name: shop.orders.Approve
    input:
      - {{name: approval_id, type: shop.orders.ApprovalId}}
      - {{name: order_id, type: shop.orders.OrderId}}
    outcomes:
      - name: no-order
        when_related: {{via: input.order_id, exists: false}}
        error: shop.orders.Refused
{refusals}      - name: approved
        creates: shop.orders.Approval
        instance: approval_id
        sets: {{order_id: input.order_id}}
        emits: [shop.orders.Approved]
        payload: {{shop.orders.Approved: {{approval_id: input.approval_id}}}}
views:
  - name: shop.orders.Orders
    source: shop.orders.Order
    consistency: read_your_writes
    fields:
      - {{name: order_id, type: shop.orders.OrderId}}
      - {{name: state, type: shop.orders.Order.State}}
",
        fields = flags(&|i| format!("      - {{name: f{i}, type: Boolean}}\n")),
        sets = flags(&|i| format!("          f{i}: input.f{i}\n")),
        refusals = flags(&|i| format!(
            "      - name: line-f{i}\n        when_related:\n          entity: shop.orders.Line\n          \
             where: {{all: [order_id == input.order_id, f{i} == true]}}\n          exists: true\n        \
             error: shop.orders.Refused\n"
        )),
    )
}

/// The most selectors the synthesis of [`approvals`]`(3)` may arrange rather than take from the
/// attempt before; 873 when every attempt arranged every selector again, 404 when each prefix of
/// counts is arranged once.
const SELECTORS_BOUND: u64 = 600;

/// The arrangements the synthesis of [`approvals`]`(3)` tries: reusing what an attempt arranged
/// changes none of them. 308 while every attempt giving lines to a `line-f<i>` selector was tried
/// for a branch answering after that refusal, which needs those lines absent; after the first such
/// attempt failed, each of them failed too.
const APPROVALS_TRIED: u64 = 75;

#[test]
fn a_command_refusing_on_several_row_sets_arranges_each_prefix_once() {
    let ir = compiled(&approvals(3));
    let ((synthesis, tried), arranged) =
        row_set_selectors_arranged(|| row_set_arrangements_tried(|| synthesize(&ir)));
    let refusals: Vec<String> = synthesis.refusals.iter().map(ToString::to_string).collect();
    let scenarios: Vec<String> = synthesis
        .suite
        .scenarios
        .keys()
        .map(ToString::to_string)
        .filter(|id| id.starts_with("shop.orders.Approve/"))
        .collect();
    assert!(
        arranged <= SELECTORS_BOUND,
        "{arranged} selectors arranged, more than {SELECTORS_BOUND}; {tried} arrangements tried\n\
         scenarios: {scenarios:#?}\nrefusals: {refusals:#?}"
    );
    assert_eq!(tried, APPROVALS_TRIED, "the same arrangements are tried");
    assert_eq!(
        scenarios,
        [
            "shop.orders.Approve/outcome/approved",
            "shop.orders.Approve/outcome/line-f1",
            "shop.orders.Approve/outcome/line-f2",
            "shop.orders.Approve/outcome/no-order",
        ],
        "the scenarios of `Approve`\nrefusals: {refusals:#?}"
    );
}

/// The branches of each model below are prepared more than once from one context: before, every
/// request searched every arrangement afresh (8 made for 8 asked under 7 keys, and 3 for 3 under
/// 2). A later request reads the first's preparation. Where a branch is made under two keys, the
/// message names the parts of its keys that differ.
#[test]
fn a_row_set_branch_asked_again_in_the_same_context_is_prepared_once() {
    for name in [
        "filtered-related-reads.yaml",
        "row-set-refusal-beside-the-addressed-related-row.yaml",
    ] {
        let ir = compiled(&fixture(name));
        let (_, preparations) = with_jobs(NonZeroUsize::MIN, || {
            row_set_preparations(|| synthesize(&ir))
        });
        let Preparations { asked, made, keys } = &preparations;
        let mut branches: BTreeMap<String, Vec<&String>> = BTreeMap::new();
        for key in keys {
            let branch = key.splitn(3, '|').take(2).collect::<Vec<_>>().join("|");
            branches.entry(branch).or_default().push(key);
        }
        let differing: Vec<String> = branches
            .iter()
            .filter(|(_, keys)| keys.len() > 1)
            .map(|(branch, keys)| {
                let parts: Vec<Vec<&str>> =
                    keys.iter().map(|key| key.split('|').collect()).collect();
                let apart: Vec<String> = (0..parts[0].len())
                    .filter(|at| {
                        parts
                            .iter()
                            .any(|other| other.get(*at) != parts[0].get(*at))
                    })
                    .map(|at| {
                        parts
                            .iter()
                            .map(|key| key.get(at).copied().unwrap_or("-"))
                            .collect::<Vec<_>>()
                            .join(" / ")
                    })
                    .collect();
                format!("{branch}: {apart:?}")
            })
            .collect();
        assert!(
            made < asked,
            "{name}: {made} preparations made for {asked} asked, under {} keys: none answered \
             from memory\nbranches made under several keys: {differing:#?}",
            keys.len()
        );
        assert_eq!(
            *made,
            keys.len() as u64,
            "{name}: a preparation made twice under one key\nbranches made under several keys: \
             {differing:#?}"
        );
    }
}

/// The suite and the refusals of `text`, synthesized at one job with the preparations kept and
/// with each made afresh.
fn kept_and_fresh(text: &str) -> (String, String) {
    let ir = compiled(text);
    let shown = |synthesis: &Synthesis| {
        format!(
            "{}\n{:?}",
            serde_json::to_string(&synthesis.suite).expect("the suite serializes"),
            synthesis.refusals
        )
    };
    with_jobs(NonZeroUsize::MIN, || {
        let kept = synthesize(&ir);
        let fresh = row_set_preparations_unkept(|| synthesize(&ir));
        (shown(&kept), shown(&fresh))
    })
}

/// A model the row-set targets read, under `tests/fixtures/`.
fn fixture(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// One test per model: its suite is the same bytes with the preparations kept and made afresh.
macro_rules! kept_preparations_write_the_fresh_bytes {
    ($($test:ident: $text:expr;)*) => {
        $(
            #[test]
            fn $test() {
                let (kept, fresh) = kept_and_fresh(&$text);
                assert!(kept == fresh, "the suite differs with the preparations kept");
            }
        )*
    };
}

kept_preparations_write_the_fresh_bytes! {
    kept_preparations_approvals_2: approvals(2);
    kept_preparations_approvals_3: approvals(3);
    kept_preparations_approvals_4: approvals(4);
    kept_preparations_filtered_related_reads: fixture("filtered-related-reads.yaml");
    kept_preparations_identity_beside_row_set: fixture("../../../../specify/ess-domain/tests/fixtures/identity-beside-row-set.yaml");
    kept_preparations_nested_ordered_heads: fixture("nested-ordered-heads.yaml");
    kept_preparations_now_stored_rows: fixture("now-stored-rows.yaml");
    kept_preparations_row_set_creator_predicate_guard: fixture("row-set-creator-predicate-guard.yaml");
    kept_preparations_row_set_refusal_beside_a_named_related_row:
        fixture("row-set-refusal-beside-a-named-related-row.yaml");
    kept_preparations_row_set_refusal_beside_the_addressed_related_row:
        fixture("row-set-refusal-beside-the-addressed-related-row.yaml");
    kept_preparations_row_set_upsert: fixture("row-set-upsert.yaml");
    kept_preparations_two_related_selectors: fixture("two-related-selectors.yaml");
    kept_preparations_two_sided_pick: fixture("two-sided-pick.yaml");
    kept_preparations_unique_within_scope: fixture("unique-within-scope.yaml");
}

#[test]
fn the_bounded_search_is_deterministic() {
    let ir = compiled(&model());
    let (first, tried) = row_set_arrangements_tried(|| synthesize(&ir));
    let (second, again) = row_set_arrangements_tried(|| synthesize(&ir));
    assert_eq!(tried, again, "the same arrangements are tried each time");
    assert_eq!(
        serde_json::to_string(&first.suite).expect("the suite serializes"),
        serde_json::to_string(&second.suite).expect("the suite serializes"),
    );
    assert_eq!(
        format!("{:?}", first.refusals),
        format!("{:?}", second.refusals)
    );
}

/// A board of cards and of pins between them, with [`board`]'s rules written in at `RULES`.
const BOARD: &str = "format: ess/37
system: demo
version: v1
domain: demo.board
types:
  - {name: demo.board.BoardId, kind: newtype, of: Uuid}
  - {name: demo.board.CardId, kind: newtype, of: Uuid}
  - {name: demo.board.PinId, kind: newtype, of: Uuid}
  - {name: demo.board.Kind, kind: enum, variants: [A, B, K0, K1, K2, K3, K4, K5, K6, K7, Other]}
entities:
  - name: demo.board.Board
    identity: {name: board_id, type: demo.board.BoardId}
    fields:
      - {name: title, type: String}
    lifecycle:
      initial: Draft
      states: [Draft, Closed]
      terminal: [Closed]
      transitions:
        - {name: close, from: [Draft], to: Closed}
  - name: demo.board.Card
    identity: {name: card_id, type: demo.board.CardId}
    fields:
      - {name: board_id, type: demo.board.BoardId}
      - {name: kind, type: demo.board.Kind}
      - {name: name, type: String}
      - {name: parent_id, type: Optional<demo.board.CardId>}
    relations:
      - {name: parent, kind: references, target: demo.board.Card, cardinality: one, via: parent_id}
    lifecycle:
      initial: Present
      states: [Present]
      terminal: [Present]
  - name: demo.board.Pin
    identity: {name: pin_id, type: demo.board.PinId}
    fields:
      - {name: board_id, type: demo.board.BoardId}
      - {name: from_card_id, type: demo.board.CardId}
      - {name: to_card_id, type: demo.board.CardId}
      - {name: label, type: String}
    relations:
      - {name: from, kind: references, target: demo.board.Card, cardinality: one, via: from_card_id}
      - {name: to, kind: references, target: demo.board.Card, cardinality: one, via: to_card_id}
    lifecycle:
      initial: Present
      states: [Present]
      terminal: [Present]
errors:
  - {name: demo.board.Refused, summary: Refused., fields: []}
events:
  - name: demo.board.Opened
    fields:
      - {name: board_id, type: demo.board.BoardId}
  - name: demo.board.CardAdded
    fields:
      - {name: card_id, type: demo.board.CardId}
  - name: demo.board.PinAdded
    fields:
      - {name: pin_id, type: demo.board.PinId}
  - name: demo.board.Closed
    fields:
      - {name: board_id, type: demo.board.BoardId}
commands:
  - name: demo.board.OpenBoard
    input:
      - {name: board_id, type: demo.board.BoardId}
      - {name: title, type: String}
    outcomes:
      - name: opened
        creates: demo.board.Board
        instance: board_id
        sets: {title: input.title}
        emits: [demo.board.Opened]
        payload:
          demo.board.Opened: {board_id: input.board_id}
  - name: demo.board.AddCard
    input:
      - {name: card_id, type: demo.board.CardId}
      - {name: board_id, type: demo.board.BoardId}
      - {name: kind, type: demo.board.Kind}
      - {name: name, type: String}
    outcomes:
      - name: no-such-board
        when_related: {via: input.board_id, exists: false}
        error: demo.board.Refused
      - name: board-closed
        when_related: {via: input.board_id, predicate: state != Draft}
        error: demo.board.Refused
      - name: name-taken
        when_related:
          entity: demo.board.Card
          where:
            all:
              - board_id == input.board_id
              - name == input.name
          exists: true
        error: demo.board.Refused
      - name: added
        creates: demo.board.Card
        instance: card_id
        sets: {board_id: input.board_id, kind: input.kind, name: input.name}
        emits: [demo.board.CardAdded]
        payload:
          demo.board.CardAdded: {card_id: input.card_id}
  - name: demo.board.AddPin
    input:
      - {name: pin_id, type: demo.board.PinId}
      - {name: board_id, type: demo.board.BoardId}
      - {name: from_card_id, type: demo.board.CardId}
      - {name: to_card_id, type: demo.board.CardId}
      - {name: label, type: String}
    outcomes:
      - name: no-such-board
        when_related: {via: input.board_id, exists: false}
        error: demo.board.Refused
      - name: unknown-from
        when_related: {via: input.from_card_id, exists: false}
        error: demo.board.Refused
      - name: unknown-to
        when_related: {via: input.to_card_id, exists: false}
        error: demo.board.Refused
      - name: board-closed
        when_related: {via: input.board_id, predicate: state != Draft}
        error: demo.board.Refused
      - name: foreign-from
        when_related: {via: input.from_card_id, predicate: board_id != input.board_id}
        error: demo.board.Refused
      - name: foreign-to
        when_related: {via: input.to_card_id, predicate: board_id != input.board_id}
        error: demo.board.Refused
      - name: second-pin
        when_related:
          entity: demo.board.Pin
          where:
            all:
              - to_card_id == input.to_card_id
              - label == input.label
          exists: true
        error: demo.board.Refused
      - name: added
        creates: demo.board.Pin
        instance: pin_id
        sets: {board_id: input.board_id, from_card_id: input.from_card_id, to_card_id: input.to_card_id, label: input.label}
        emits: [demo.board.PinAdded]
        payload:
          demo.board.PinAdded: {pin_id: input.pin_id}
  - name: demo.board.PlaceCard
    input:
      - {name: card_id, type: demo.board.CardId}
      - {name: parent_id, type: demo.board.CardId}
    outcomes:
      - name: no-such-card
        unknown_instance: true
        error: demo.board.Refused
      - name: unknown-parent
        when_related: {via: input.parent_id, exists: false}
        error: demo.board.Refused
      - name: placed
        updates: demo.board.Card
        instance: card_id
        sets: {parent_id: input.parent_id}
        emits: [demo.board.CardAdded]
        payload:
          demo.board.CardAdded: {card_id: input.card_id}
  - name: demo.board.Close
    input:
      - {name: board_id, type: demo.board.BoardId}
    outcomes:
      - name: no-such-board
        unknown_instance: true
        error: demo.board.Refused
      - name: empty
        when_related:
          entity: demo.board.Card
          where: board_id == input.board_id
          exists: false
        error: demo.board.Refused
      - name: loose-a
        when_related:
          entity: demo.board.Card
          where:
            all:
              - board_id == input.board_id
              - kind == A
              - not defined(parent_id)
          exists: true
        error: demo.board.Refused
      - name: loose-b
        when_related:
          entity: demo.board.Card
          where:
            all:
              - board_id == input.board_id
              - kind == B
              - not defined(parent_id)
          exists: true
        error: demo.board.Refused
RULES      - name: closed
        moves: demo.board.Board.close
        instance: board_id
        emits: [demo.board.Closed]
        payload:
          demo.board.Closed: {board_id: input.board_id}
      - name: wrong-state
        wrong_state: true
        error: demo.board.Refused
";

/// `board`'s rule `rule`: `Close` is refused while a card of kind `K<rule>` on the board has no pin
/// labelled `L<rule>` to it, a row-set refusal whose filter carries a not-exists related-row test.
fn board_rule(rule: usize) -> String {
    format!(
        "      - name: rule-{rule}\n        when_related:\n          entity: demo.board.Card\n          \
         where:\n            all:\n              - board_id == input.board_id\n              - kind == \
         K{rule}\n              - not:\n                  exists:\n                    in: {{entity: \
         demo.board.Pin}}\n                    as: pin\n                    that:\n                      \
         all:\n                        - pin.to_card_id == card_id\n                        - \
         pin.label == \"L{rule}\"\n          exists: true\n        error: demo.board.Refused\n"
    )
}

/// A board whose `Close` is refused while the board has no card (`empty`), while a card of kind A
/// or B has no parent (`loose-a`, `loose-b`), and by `rules` rules of [`board_rule`].
fn board(rules: usize) -> String {
    BOARD.replacen("RULES", &(0..rules).map(board_rule).collect::<String>(), 1)
}

/// The most rows the synthesis of [`board`] may search for, at two and at four rules: 221 and 377
/// when a search asked again is answered from memory and no attempt gives rows to a selector
/// `empty` needs empty after one failed; 18,914 and 59,354 before.
const BOARD_SEARCHED_BOUND: [u64; 2] = [300, 500];

/// `Close` reads one selector per refusal over the board's cards. `empty` holds only while the
/// board has no card, so every attempt giving a card to any other selector fails behind it, and
/// each failure searched the creator of each decoy and each selected row again with the same
/// arguments: two rules more tripled the rows searched (18,914 at two rules, 59,354 at four; 246 s
/// for both in a debug build). Now two rules more add fewer rows than two rules cost.
#[test]
fn rules_beside_a_refusal_needing_no_rows_add_searches_linearly() {
    let searched = |rules: usize| {
        let ir = compiled(&board(rules));
        let (synthesis, searched) = with_jobs(NonZeroUsize::MIN, || {
            row_set_rows_searched(|| synthesize(&ir))
        });
        let closes: Vec<String> = synthesis
            .suite
            .scenarios
            .keys()
            .map(ToString::to_string)
            .filter(|id| id.starts_with("demo.board.Close/"))
            .collect();
        (searched, closes)
    };
    let (two, two_closes) = searched(2);
    let (four, four_closes) = searched(4);
    assert!(
        two <= BOARD_SEARCHED_BOUND[0] && four <= BOARD_SEARCHED_BOUND[1],
        "{two} rows searched at two rules and {four} at four, more than {BOARD_SEARCHED_BOUND:?}"
    );
    assert!(
        four - two <= two,
        "two rules more searched {} rows, more than the {two} of two rules",
        four - two
    );
    for closes in [two_closes, four_closes] {
        assert_eq!(
            closes,
            [
                "demo.board.Close/outcome/empty",
                "demo.board.Close/outcome/loose-a",
                "demo.board.Close/outcome/loose-b",
                "demo.board.Close/outcome/no-such-board",
                "demo.board.Close/outcome/rule-0",
            ],
            "the scenarios of `Close`"
        );
    }
}
