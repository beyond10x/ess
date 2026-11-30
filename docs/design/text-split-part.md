# One part of a text cut at a separator: `split_part(text, separator, position)`

Status: decided for `ess/40`. Story `story:a-text-is-split-at-a-separator-and-its-parts-are-read`,
first acceptance bullet and its second report (the scope of an identity read in a command guard).
The token predicate of the story's second bullet (`any_of` over the parts of a parameter) is not
decided here and stays owed.

## Need

An identity written `<scope>:<name>` carries the identity of another row in its first part and in
no stored field. A command that reads that row by identity (`when_related: {via: input.plan_id}`)
must refuse a unit of another scope: "the part of `input.unit_id` before the first `:` is not the
related row's identity". No form reads that part. `starts_with` against the other identity is no
substitute: a plan `ab` is a prefix of the unit `abc:x`, and an operand cannot carry the separator.

## The form

```text
split_part(<text>, "<separator>", <position>)
```

One function of the expression language (`prim/expr.rs`, [`generic-language-features.md` §
G1](generic-language-features.md#g1-the-expression-language)), spelled as every other call; the
grammar gains no token. The name and the counting are SQL's `split_part`.

- `<text>` is an expression of kind `String`: a `String` read, a newtype of one at any depth (an
  identity of such a newtype included), or another `split_part`.
- `<separator>` is a double-quoted text literal of at least one character. An empty or computed
  separator is refused when the expression is read.
- `<position>` is a whole-number literal, never `0`: `1` is the first part, `2` the second, `-1`
  the last, `-2` the one before it. A computed position is refused when the expression is read.

The parts are the text cut at every occurrence of the separator, left to right, without overlap,
as Rust's `str::split` and Go's `strings.Split` cut it. Adjacent separators leave an empty part
between them (`"a::b"` has the parts `a`, empty, `b`); a separator first or last leaves an empty
first or last part; a text without the separator is one part, itself; the empty text is one empty
part. Matching is by bytes of the UTF-8 encoding: no case folding, no normalization.

## Types and absence

| position | type | value past the parts |
|---|---|---|
| `1`, `-1` | `String` | none: every text has a first and a last part |
| any other | `Optional<String>` | absent |

An `Optional` text makes the result `Optional` and an absent text passes its absence on, as every
function but `coalesce` does. An absent part is `coalesce(split_part(name, ".", 2), "")` where the
author wants a default; in a guard a comparison over an absent part is `Unknown`, as over any
absent value.

A comparison holds the part as a `String`; a newtype of `String` on the other side compares with it,
as two newtypes of one representation compare (`split_part(input.unit_id, ":", 1) !=
input.plan_id` compares a `String` with a `PlanId`).

## The related row's identity in a predicate

A `when_related:` predicate reads the related row's stored fields bare and the input as
`input.<field>`; the row's identity is no stored field, and the input that names the row carries
it. A bare word the predicate cannot read as a field was the text it spells: in
`split_part(input.unit_id, ":", 1) != plan_id` the right side was the text `"plan_id"`, so every
unit was refused, the one of the related plan included, and validation said nothing. The
requester's own guard was written that way.

From `ess/40` such a word is refused as `type_mismatch` where it spells the related row's identity
or an input field that is no stored field of the row, naming what it reads and the repair:
"reads `plan_id` as the text literal "plan_id", not the identity of the related `Plan`: this site
reads it as `input.plan_id`". The rule covers the operands of `==`, `!=` and the orderings, and
the operand of a string operator (`starts_with`, `equals_ignore_case`, …). A quoted text is text
in every format, and below `ess/40` the bare word keeps its reading, so no model validating
before changes meaning; the refusal only turns a silent misreading into a named one.

## Where it is admitted, and the format

Wherever a function of a fact is admitted, from `ess/40`: a command outcome's guards (`when:`,
`when_subject:`, a `when_related:` predicate) on the left or the right of a comparison, under the
rules of `ess/27` and `ess/29`, and an `{expr: …}` value (`sets:`, `payload:`, a computed view
field, a measure input). Below `ess/40` each is refused as `unsupported_format_version` naming
`ess/40`; at `ess/39` and below the name was no function and was refused as
`undeclared_reference`. A model without the call keeps its IR bytes. The IR carries the call as
the expression's canonical text (`{expr: "split_part(input.unit_id, \":\", 1)"}`); no persisted
field is added and no suite format moves, because a function of a fact is never carried into a
suite.

## How each target decides it

| target | how |
|---|---|
| interpreted target, synthesis | the shared evaluator (`Expr::evaluate`), one rule for both |
| generated Rust behaviour | `text_part(&value, separator, position)`, a helper beside `equal`: `str::split` and an index from either end, `None` past the parts |
| generated Go behaviour | `textPart(value, separator, position)`: `strings.Split` and an index from either end, `nil` past the parts |
| view filter, selector, invariant | not admitted: a function of a fact is a command guard's only |
| Entity Runtime | refused as every call, `FunctionCallUnsupported` |
| JSON Schema, OpenAPI | unchanged: a guard projects nothing |

The generated behaviours decide one `split_part` of a `String` read; a part of a part, and any
other function around it, keep the command an obligation named by the expression, as before.

## How synthesis witnesses it

A guard is satisfied backwards and the function has no inverse a ladder walks, so the text is
composed, as `starts_with` against another input is (beyond10x/ess#200). For each comparison of
`split_part(x, s, n)` with a literal or another text `y`, the text input `x` is tried at:

1. a text holding `y` as part `n` and `x`'s own base text as a further part (`y:base` for `n = 1`,
   `base:y` for `n = -1`): it selects the branch the equality selects, and a target that reads the
   whole text reads `y:base` and decides it the other way;
2. `x`'s base text, which holds no separator and is its own only part: it selects the branch the
   inequality selects, as an identity without the scope does;
3. a text holding `y` at another position only: a target that reads another part decides it the
   other way.

Where `y` is another input, `y` is also tried at the part of `x`'s base. A part compared with its
own text (`split_part(x, s, n) != x`) is decided by whether `x` holds the separator at all: `x` is
tried at its base at position `n` with its next instance's witness beside it, so the two parts
differ.

In a `when_related:` predicate both texts are often identities the scenario does not choose
freely: `input.unit_id` names the unit the command acts on, created before the send, and
`input.plan_id` names the related plan. Three rules make the witness the rows the send names:

1. A predicate reading the input that names the related row (`input.plan_id`) is decided on the
   identity that row was created under, and every input naming the row the command acts on on
   the identity that row was created under: those are the values the send carries. Before, a
   predicate reading only inputs was decided on values chosen apart from the rows, so `entered`
   was asserted on `plan_id == unit_id` and then sent naming a plan created under another
   identity; the model refused it. This holds for every such predicate, not only a part.
2. The related row's search is steered by that predicate carried onto the row's identity, every
   other input held where the arrangement fixed it and a part of it evaluated there:
   `split_part("a:b", ":", 1) != plan_id` becomes `"a" != <identity>`, so the plan is created
   under `a` for the accepting branch and beside it for the refusal.
3. The row the command acts on, where a predicate cuts its identity, is created under a text that
   holds every separator cut at, its creator steered by `split_part(<identity>, s, n) !=
   <identity>`: the unit is `unit_id:unit_id-1`, and the plan of rule 2 is `unit_id`. A target
   reading the whole text, or the last part, refuses the accepting branch.

So the accepting branch is witnessed on a scope naming the related row and another part beside
it, and the refusal on a scope naming another row. A unit without the separator is not witnessed
there: the one scenario of each branch is spent on the reading a faulty target gets wrong.

## Not taken

- A qualified-identity type kind that declares its parts: a new kind for one reading of a text.
- An index, `split(s, ":")[0]`: a token the grammar does not have, and a list value no other
  position computes.
- A composed operand of a text operator, `{starts_with: {concat: …}}`: a second spelling of what
  the part and `==` say.
- `qualifier(x)`: a second spelling of `split_part(x, ":", 1)` with the separator fixed.
