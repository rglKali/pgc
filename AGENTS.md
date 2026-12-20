# Working on pgc

pgc is one binary for PostgreSQL: declarative schema management with generated migrations, typed query
codegen for Go (pgx/v5), Python (asyncpg) and TypeScript (node-postgres), and a formatter and linter.
[README.md](README.md) shows it from the user's side. This file is for whoever changes it.

## Principles

- **The CLI is the product.** The parser, model and diff exist to serve the commands. Every command and
  option has `--help` that a person or an agent can act on without other docs; keep it that way, and
  update the help when behaviour changes. `--help` is the reference: what a command does, its flags,
  its rules. The README is the tour for people, and `pgc skill` (`src/cli/skill.md`) the way of
  working for agents, which points to `--help` rather than repeating it. Update the skill when the
  workflow changes; a test checks that every command and flag it names exists.
- **Offline.** No command needs a database except `schema apply`, `status`, `down`, `drift` and `dev`.
  Never use a database to analyse queries, infer types or diff schemas: everything comes from parsing
  and the schema model. A live schema is read with `pg_dump`, and parsed like the files.
- **Opinionated.** pgc is made for one way of working, not every way. Pick a sensible default and say
  what was chosen, rather than adding an option.
- **Plain SQL in, plain SQL out.** Migrations are SQL files a person can read and edit. Queries are
  explicit SQL in `.sql` files: no query builder, and no generated per-table CRUD.
- **One `db/` directory**, as dbmate has it: `db/schema.sql` (or a directory, with `[schema] path`),
  `db/migrations/`, `db/queries/`, and the generated code next to them: `pgc.go`, `pgc.py` or
  `pgc.ts`, and a file per query file.
- **Lower case SQL.** pgc writes keywords in lower case by default: in `fmt`, generated migrations, lint
  fixes, help and docs.
- **Never guess silently.** What pgc does not model is reported as ignored. What it cannot do safely is
  a warning that says what to do. Error messages say what went wrong and how to fix it.

## Layout

```
src/
  lexer.rs, keywords.rs, power.rs   tokens, the PostgreSQL 18 keyword table, operator precedence
  parser/                           SQL text -> AST (DDL and DML), and token roles for the formatter
  ast/                              the syntax tree; visit.rs walks expressions and queries
  printer/                          AST -> SQL (canonical, upper case; used for comparisons)
  schema/                           the schema model
    apply.rs                        applies a statement to the model, as PostgreSQL would
    diff.rs                         model -> model: the statements of a migration, in a safe order
    render.rs                       model -> the SQL that creates it
    names.rs                        the names PostgreSQL gives unnamed constraints and indexes
    casts.rs                        which column type changes convert by themselves
    locks.rs                        the notes on statements that lock a table
    privileges.rs                   grants and revokes, per object
    extensions.rs                   the extensions pgc knows, and their objects
    builtin_types.rs, expr.rs       PostgreSQL's types, and expressions compared as PostgreSQL stores them
  query/                            type and nullability inference for queries; functions.rs, types.rs,
                                    and the channels SQL notifies (notify.rs)
  format/                           pgc fmt: a token-based layout printer (doc.rs)
  lint/                             pgc lint: rules on the AST and the model (rules.rs)
  plpgsql/                          PL/pgSQL bodies: a parser, and a check with the query analyser
  suggest.rs                        "did you mean" for names
  cli/                              the pgc binary (clap)
    main.rs                         commands, options and their help
    config.rs                       flags, PGC_* variables, pgc.toml and the release pin
    report.rs, input.rs             messages (text and JSON), and reading files
    schema/                         pgc schema: commands (mod.rs), migration files and pgc's tables
                                    (migrations.rs), pg_dump (live.rs), the summary
    query/                          pgc query: query files (source.rs), names, and Go, Python and
                                    TypeScript codegen (go.rs, py.rs, ts.rs)
    tidy.rs                         pgc fmt and pgc lint
    skill.rs, skill.md              pgc skill: how to work with pgc, for agents
tests/                              integration tests, one file per area
  pg.rs, pg/                        migrations checked on a real PostgreSQL: schema pairs, the
                                    regression schema, and the differences known
  codegen.rs, codegen/              generated code checked with each language's own tools, on a
                                    schema with every type codegen maps
  common/                           a throwaway PostgreSQL cluster, for those two
  plpgsql/valid.sql                 PL/pgSQL that PostgreSQL 18 creates; pgc must accept it
```

## Checking changes

```sh
cargo fmt && cargo clippy --all-targets && cargo test
```

`tests/diff.rs` checks migrations against the model. Its `migrate(old, new)` diffs two schemas, applies
the migration to the old model, and requires that it gives exactly the new one with nothing left to do.
Add a case there for every diff bug.

The model can be wrong in the same way on both sides, so diff changes are also checked on a real
PostgreSQL. `tests/pg.rs` and `tests/codegen.rs` are ignored by a plain `cargo test`, since they need
PostgreSQL and other tools; run them with `--ignored`:

```sh
PG_BIN=/path/to/postgresql/18/bin cargo test --test pg -- --ignored --nocapture    # everything
PG_BIN=... PG_CHECK=partitions cargo test --test pg -- --ignored --nocapture       # one pair
```

The test starts a throwaway cluster. For each `tests/pg/NAME.old.sql` and `NAME.new.sql`, in both
directions, it migrates a database with `pgc schema gen` and `apply`. It then compares `pg_dump` with a
database made from the target directly. It also runs the PostgreSQL regression schema from and to an
empty database.
- Pairs named in `tests/pg/one-way` are checked forwards only.
- `tests/pg/regression.known` holds the accepted differences: the known gaps below. A new difference
  fails the check. `PG_CHECK_ACCEPT=1` writes what it finds there, for a gap that changed: review
  the diff of the file.

Add a pair when changing the diff. Run it before committing diff or model changes.

`tests/pg.rs` also prepares each query of `tests/pg/queries` and `tests/codegen` on PostgreSQL. A
query pgc accepts must prepare, with the types pgc gives its parameters and columns; one marked
`-- postgres refuses` must be refused by both. Add the query of a bug in query analysis there, as
PostgreSQL has it; run it before committing changes to `src/query/`.

Codegen changes are checked with the tools of each language, which the tests in `tests/cli.rs` cannot
stand in for:

```sh
PG_BIN=/path/to/postgresql/18/bin cargo test --test codegen -- --ignored    # go, python, typescript
cargo test --test codegen typescript -- --ignored                           # one language
```

Each test generates code for `tests/codegen`, then runs `go vet` and `gofmt`; `ruff check`, `ruff format
--check` and `ty`; `tsc` with every strict option and `prettier --check`. With `PG_BIN`, it also runs
the TypeScript on PostgreSQL (`tests/codegen/main.ts`), which checks every value read back. Add a type
to the fixture when codegen learns one. Run it before committing codegen changes.

`pgc fmt` must never change statements. Its tests check that `to_sql(parse(input))` equals
`to_sql(parse(output))`, and that formatting twice changes nothing. Keep both true for new layout rules.

A PL/pgSQL construct pgc learns goes in `tests/plpgsql/valid.sql`: pgc must never refuse a body
PostgreSQL accepts, since that stops `apply`. `tests/pg.rs` creates the file on PostgreSQL, with
bodies checked, so that it holds only what PostgreSQL accepts.

## Conventions

- Rust 2024, `rustfmt.toml` (width 110). No warnings from clippy.
- Comments and messages in plain English: short sentences, saying why rather than what.
- Commit messages: a short summary line, then what changed and why.
- [CHANGELOG.md](CHANGELOG.md) gets an entry under "Unreleased" for each change a user can see:
  what was wrong and what pgc does now, and under "Upgrading" what a project must do. A release
  turns "Unreleased" into its version and date.
- A release: the version in `Cargo.toml` and the pins in the docs, "Unreleased" in the changelog
  made the version, and a commit. Until 1.0 that is all: no tags, no binaries. From 1.0, a tag
  `vX.Y.Z` pushed runs `.github/workflows/release.yml`: the checks, the binaries, and the release,
  with the changelog's section as notes. It refuses a tag that is not the version in `Cargo.toml`.

## Stability

pgc is 0.x, while it is tried on real projects; the README's "Stability" says what that means.
Keep to it:

- A minor release (0.6) may change anything a user sees, with a changelog entry for each change
  and what a project must do. Prefer fixing a design to keeping it: there is no 1.x to keep yet.
- A patch (0.5.1) only fixes bugs, and changes none of what pgc writes: generated code, `fmt`
  output, the SQL `schema gen` writes and the skill's text. A project's pin (`pgc = "0.5"` in
  pgc.toml, `config::RELEASE`) runs with every patch of its release, and `pgc check` must still
  pass after one. A fix that changes what pgc writes waits for the next minor release.
- A migration a database has run keeps its meaning.
- pgc's own tables (`pgc.migrations`, `pgc.snapshots`) have a format, in `pgc.meta`
  (`migrations::FORMAT`). A change to them raises it, and upgrades a database on connect.

## How it works

### Migrations

Migrations stay explicit: the schema files are compared with what the migration files make, and
the files are what runs everywhere. `pgc schema squash` keeps their number down.

`schema gen` writes plain, transactional DDL, with a `-- note:` above each statement that locks an
existing table for longer than a moment, saying what it blocks and the lighter form to write by
hand (`src/schema/locks.rs`). Notes do not wait for a review; warnings do (`-- pgc:review`).
Migrations run in a transaction, unless all their statements cannot (the `concurrently` ones,
`migrations::mode`), and then one statement at a time; a migration that mixes both is an error.
`apply` refuses to start while the database has invalid indexes from a failed `concurrently`, and
`status` shows migrations that ran in part.

`pgc schema new NAME` writes an empty migration for a change to data, refused while the schema has
changes no migration makes. The README's "Writing migrations by hand" says when a person writes SQL
in a migration: data, enum values removed, decisions `gen` leaves to them, and the lighter forms
for large tables.

### Drift and dev databases

`pgc schema drift` and `pgc schema dev` read a live database with `pg_dump --schema-only`, parsed by
pgc's own parser (`src/cli/schema/live.rs`). Drift compares two dumps (the one recorded in
`pgc.snapshots` after `apply` or `down`, and today's), so it is exact; `dev` records the schema it
ran with the dump, and compares the files with that while the dump is unchanged.
`PG_CHECK_FALLBACK=1` on `tests/pg.rs` shows how far the comparison without a record (dump against
the replayed migrations) is from exact.

### Privileges

Each object keeps its own list of what roles other than its owner may do with it, as `grant` and
`revoke` leave it, `PUBLIC` and `with grant option` included (`src/schema/privileges.rs`); the
defaults (`execute` on functions, `usage` on types and on the `public` schema) are in it from the
start. The diff compares privileges after applying the structural changes, so an object that is
dropped and made again is compared from its defaults. Drift compares them too.

### Extensions

pgc knows `pgcrypto`, `uuid-ossp`, `citext`, `ltree`, `hstore` and `pg_trgm`
(`src/schema/extensions.rs`), and `plpgsql`, which every database has. Their types, functions and
operator classes are qualified with the extension's schema, as pg_dump writes them, so files and
dumps compare equal. Queries get the types of their functions and operators, only when the schema
creates the extension; otherwise the error says which `create extension` to add. The comment every
extension comes with is compared only when both sides have one. Other extensions are kept as
written: their types travel as text, their functions need a cast.

### PL/pgSQL

Bodies are read by `src/plpgsql/`, a parser for `pl_gram.y`'s statements that keeps the SQL in them
as ranges, and the directives at the top (`#variable_conflict`, `#print_strict_params`, `#option`).
The `plpgsql` lint rule puts each expression and query through the query analyser
(`query::analyze_with`) with the function's variables in scope, as PostgreSQL has them; a name that
is both a column and a variable is an error, unless `#variable_conflict` says which it is. `new` and
`old` are the rows of each table whose triggers call the function. `do` blocks are checked as
functions of no arguments.

What pgc cannot infer (the type of a function it does not know) is no finding: only what cannot
work is. Findings have a `Severity`: what PostgreSQL rejects when it creates the function with its
body checked (syntax, unknown variables, RAISE counts), what fails every time it runs (a column or
field the table does not have, an ambiguous name), and what may fail (a table that does not exist,
which the function may make). The first two are errors in every schema command, and `apply` checks
them in the migrations it is about to run, with the schema as it is at each; `-- noqa: plpgsql`
allows the second.

### Codegen

Each language gets a module per query file and a shared `pgc.go`, `pgc.py` or `pgc.ts`, which pgc
knows as its own by the first line; it removes its files that no query file makes any more, and
never touches others. A `:one` query that always returns a row (`count(*)`, `insert ... returning`)
returns it without the "no row" case. A single column that may be NULL comes in a row type, so that
"no row" and NULL differ.

A `:listen` query (`listen channel`) makes a function that takes a connection of its own, never a
pool: a listener on a pooled connection would hear nothing once it went back, or keep listening for
whoever takes it next. Go takes a `*pgx.Conn`, and the caller waits with `WaitForNotification`;
Python (`add_listener`) and TypeScript (the client's `notification` event) call a handler with each
payload. Each returns `stop`. Payloads are text. pgc warns about a listened channel that nothing in
the schema's functions or the queries notifies (`query::Notifications`), unless some `pg_notify`
names its channel with an expression. `tests/codegen/main.go` and `main.py` use the generated
code, so that the compiler and ty check it as the documentation says to use it; `main.ts` runs it.

TypeScript is for node-postgres, and needs nothing but `pg` at runtime and no types from it: the
`Queryable` interface in `pgc.ts` is what `Pool`, `Client` and `PoolClient` have in common. Each
query asks `pg` for PostgreSQL's text (`pgc.types`) and reads each column by its type, with the
parsers in `pgc.ts`: `pg`'s own are global and guess from type OIDs, which gives local-time dates and
unparsed arrays of enums. `int8` is `bigint`; `numeric`, `date`, `timestamp`, `time` and `interval`
are strings, as PostgreSQL writes them; enums are string unions, not `enum`s, which Node's type
stripping and `erasableSyntaxOnly` refuse. Imports end in `.js`, as `tsc` and bundlers want. The
output follows Prettier's defaults.

## Decisions

Out of scope:
- **Roles** belong to the server, carry passwords, differ per environment, and infrastructure tooling
  owns them. pgc uses them by name, and `apply` and `dev` stop when the roles the grants and policies
  name do not exist, with the SQL to create them.
- **Databases** are not modelled either, but `pgc schema dev` creates its database if it is missing
  (dev databases are disposable). `apply` never creates one.
- **Owners** and `alter default privileges`: who owns objects depends on who runs the migrations, and
  default privileges are about objects not made yet. Grants on each object say the same, in the
  schema file.
- **Functions in languages other than PL/pgSQL and SQL** are not checked.

Not taken:
- Enum values removed or reordered by `gen`: it would mean a new type, and a decision about the rows
  that hold a removed value. Enums stay add-only, and `schema new` is where a person writes it.
- A `:onerequired` return kind: inferring the queries that always return a row covers it.
- `pgc schema rehash`: `down --discard` covers editing an applied migration in development.
- `--unsafe-fixes` for type rules such as `timestamp` to `timestamptz`: such a change is not a fix
  but a change of meaning, and the migration it leads to already warns and waits for a review.
- A `version` field in the JSON output: the promise that fields are only added does the same.
- `int8` as a `number` in TypeScript, which loses precision above 2^53, or as a string, which takes
  no arithmetic.

## Later

- **More extensions**, as people need them: each is an entry in `src/schema/extensions.rs`, the
  types of its functions in `query::functions::extension_call`, and its operators in
  `query::extension_binary`.
- **PostgreSQL versions**: pgc follows PostgreSQL 18. Later: a target version, for syntax and for
  what migrations may use.
- A lint rule for writes (`insert`, `update`, `delete`) in `stable` or `immutable` functions, which
  PostgreSQL allows to be created and refuses when they run.
- **Safer migrations**, the rest: `pgc lint` rules for hand-written migrations, with the same checks
  as the notes of `schema gen` (`src/schema/locks.rs`).

## Known gaps

- Partitions' copies of a parent's index or constraint keep the names PostgreSQL gives them. pgc does not
  model custom names for them (pg_dump writes them when a table was attached with its own index). A
  parent index made `on only` and left invalid on purpose is not modelled either. See
  `tests/pg/regression.known`.
- `pgc schema drift` without a record compares a dump with the replayed migrations, and shows
  differences that are only spelling: views whose tables are not qualified with their schema, the
  `with no data` that pg_dump writes on every materialized view, collations, and comments. Types
  of extensions that pgc does not know are spelled as written. `--accept` records the database as it is.
- Removing or reordering enum values needs a new type, which pgc leaves to the user, with a warning;
  the README's "Writing migrations by hand" has the SQL.
- Privileges on the columns of views are not modelled: grant on the whole view. A migration that
  makes an object again restores its grants; one written by hand must do the same.
- `timestamptz` in TypeScript is a `Date`, to the millisecond: PostgreSQL keeps microseconds.
- Arrays with more than one dimension come out as nested arrays, though the generated types say one
  dimension: PostgreSQL's types do not say how many.
