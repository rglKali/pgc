# Working on pgc

pgc is one binary for PostgreSQL: declarative schema management with generated migrations, typed query
codegen for Go (pgx/v5) and Python (asyncpg), and a formatter and linter. [README.md](README.md) shows it
from the user's side. This file is for whoever changes it.

## Principles

- **The CLI is the product.** The parser, model and diff exist to serve the commands. Every command and
  option has `--help` that a person or an agent can act on without other docs; keep it that way, and
  update the help when behaviour changes.
- **Offline.** No command needs a database except `schema apply`, `status`, `down`, `drift` and `dev`.
  Never use a database to analyse queries, infer types or diff schemas: everything comes from parsing
  and the schema model. A live schema is read with `pg_dump`, and parsed like the files.
- **Opinionated.** pgc is made for one way of working, not every way. Pick a sensible default and say
  what was chosen, rather than adding an option.
- **Plain SQL in, plain SQL out.** Migrations are SQL files a person can read and edit. Queries are
  explicit SQL in `.sql` files: no query builder, and no generated per-table CRUD.
- **One `db/` directory**, as dbmate has it: `db/schema.sql` (or a directory, with `[schema] path`),
  `db/migrations/`, `db/queries/`, and the generated code next to them: `db/pgc.go` (or `pgc.py`)
  and a file per query file.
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
  query/                            type and nullability inference for queries
  format/                           pgc fmt: a token-based layout printer (doc.rs)
  lint/                             pgc lint: rules on the AST and the model
  plpgsql/                          PL/pgSQL bodies: a parser, and a check with the query analyser
  cli/                              the pgc binary (clap)
    main.rs                         commands, options and their help
    config.rs                       flags, PGC_* variables and pgc.toml
    schema/                         pgc schema: commands, migration files, the summary
    query/                          pgc query: Go and Python codegen
    tidy.rs                         pgc fmt and pgc lint
tests/                              integration tests, one file per area
tests/pg/                           schema pairs and the regression schema for scripts/pg-check
scripts/pg-check                    migrations checked on a real PostgreSQL
```

## Checking changes

```sh
cargo fmt && cargo clippy --all-targets && cargo test
```

`tests/diff.rs` checks migrations against the model. Its `migrate(old, new)` diffs two schemas, applies
the migration to the old model, and requires that it gives exactly the new one with nothing left to do.
Add a case there for every diff bug.

The model can be wrong in the same way on both sides, so diff changes are also checked on a real
PostgreSQL:

```sh
PG_BIN=/path/to/postgresql/18/bin scripts/pg-check          # everything
PG_BIN=... scripts/pg-check partitions                      # one pair
```

The script starts a throwaway cluster. For each `tests/pg/NAME.old.sql` and `NAME.new.sql`, in both
directions, it migrates a database with `pgc schema gen` and `apply`. It then compares `pg_dump` with a
database made from the target directly. It also runs the PostgreSQL regression schema from and to an
empty database.
- Pairs named in `tests/pg/one-way` are checked forwards only.
- `tests/pg/regression.known` holds the accepted differences: the known gaps below. A new difference
  fails the check.

Add a pair when changing the diff. Run it before committing diff or model changes.

`pgc fmt` must never change statements. Its tests check that `to_sql(parse(input))` equals
`to_sql(parse(output))`, and that formatting twice changes nothing. Keep both true for new layout rules.

## Conventions

- Rust 2024, `rustfmt.toml` (width 110). No warnings from clippy.
- Comments and messages in plain English: short sentences, saying why rather than what.
- Commit messages: a short summary line, then what changed and why.

## Roadmap

Migrations stay explicit: the schema file is compared with what the migration files make, and the files
are what runs everywhere. `pgc schema squash` keeps their number down. `pgc schema drift` and `pgc
schema dev` read a live database with `pg_dump --schema-only`, parsed by pgc's own parser (`src/cli/
schema/live.rs`). Drift compares two dumps (the one recorded in `pgc.snapshots` after `apply` or
`down`, and today's), so it is exact; `dev` records the schema it ran with the dump, and compares the
files with that while the dump is unchanged. `PG_CHECK_FALLBACK=1 scripts/pg-check` shows how far the
comparison without a record (dump against the replayed migrations) is from exact.

### Privileges, roles and databases

Done: **privileges** (`src/schema/privileges.rs`). Each object keeps its own list of what roles
other than its owner may do with it, as `grant` and `revoke` leave it, `PUBLIC` and `with grant
option` included; the defaults (`execute` on functions, `usage` on types and on the `public`
schema) are in it from the start. The diff compares privileges after applying the structural
changes, so an object that is dropped and made again is compared from its defaults. Drift
compares them too.

Out of scope, by choice:
- **Roles** belong to the server, carry passwords, differ per environment, and infrastructure
  tooling owns them. pgc uses them by name, and `apply` and `dev` stop when the roles the grants
  and policies name do not exist, with the SQL to create them.
- **Databases** are not modelled either, but `pgc schema dev` creates its database if it is
  missing (dev databases are disposable). `apply` never creates one.
- **Owners** and `alter default privileges`: who owns objects depends on who runs the migrations,
  and default privileges are about objects not made yet. Grants on each object say the same, in
  the schema file.

### Extensions

Done: pgc knows `pgcrypto`, `uuid-ossp`, `citext`, `ltree`, `hstore` and `pg_trgm`
(`src/schema/extensions.rs`), and `plpgsql`, which every database has. Their types, functions
and operator classes are qualified with the extension's schema, as pg_dump writes them, so files
and dumps compare equal. Queries get the types of their functions and operators, only when the
schema creates the extension; otherwise the error says which `create extension` to add. The
comment every extension comes with is compared only when both sides have one. Other extensions
are kept as written: their types travel as text, their functions need a cast.

### Triggers and PL/pgSQL

Done: triggers were modelled already (`instead of` on views, constraint triggers, transition
tables, `when`, enabling); `tests/pg/triggers` checks their migrations. PL/pgSQL bodies are read by
`src/plpgsql/`, a parser for `pl_gram.y`'s statements that keeps the SQL in them as ranges, and
checked by the `plpgsql` lint rule: each expression and query goes through the query analyser
(`query::analyze_with`) with the function's variables in scope, as PostgreSQL has them, and an
error where a name is both a column and a variable (`variable_conflict = error`). `new` and `old`
are the rows of each table whose triggers call the function. What pgc cannot infer (the type of a
function it does not know) is no finding: only what cannot work is. Findings have a `Severity`: what
PostgreSQL rejects when it creates the function with its body checked (syntax, unknown variables,
RAISE counts), what fails every time it runs (a column or field the table does not have, a name
that is both a column and a variable), and what may fail (a table that does not exist, which the
function may make). The first two are errors in every schema command, and `apply` checks them in
the migrations it is about to run, with the schema as it is at each; `-- noqa: plpgsql` allows the
second. `do` blocks are checked as functions of no arguments. Functions in other languages are out of scope.

### Hand-written migrations

Done: `pgc schema new NAME` writes an empty migration for a change to data, refused while the
schema has changes no migration makes. The README's "Writing migrations by hand" says when a
person writes SQL in a migration: data (`schema new`), decisions `gen` leaves to them (renames,
enum values removed), and the lighter forms for large tables. Enums stay add-only in `gen`, by
choice: removing a value is a decision about the rows that hold it.

### Safer migrations

Done: `schema gen` writes plain, transactional DDL, with a `-- note:` above each statement that
locks an existing table for longer than a moment, saying what it blocks and the lighter form to
write by hand (`src/schema/locks.rs`). Notes do not wait for a review. Migrations run in a
transaction, unless all their statements cannot (the `concurrently` ones, `migrations::mode`),
and then one statement at a time; a migration that mixes both is an error.

### From an outside DX review (pgc 0.1.0)

Done: the codegen bugs (`?column?`, `int | None | None`, `:one` queries that always return a row),
the `-- pgc:review` gate, `apply --no-generate` and `CI`, settings flags only where they are used,
`status` with edited migrations, `--format json`, `pgc check`, the `foreign-key-type` rule, the
placeholder doc warning, `apply --dry-run --sql`, completions and "did you mean".

From the review of 0.3.2, before 1.0, done: `#variable_conflict`, `#print_strict_params` and
`#option` at the top of a body (`#variable_conflict` decides what an ambiguous name means); the
release pin (`pgc = "1.0"` in pgc.toml, `config::RELEASE`), with the release in the first line of
generated files; `pgc.meta`, the format of pgc's own tables (`migrations::FORMAT`), checked on
connect; the README's "Stability", which says what 1.x keeps. Keep to it: generated code, `fmt`
output and generated SQL change only in a minor release; JSON fields are only added; flags and
`pgc.toml` keys are deprecated, not removed, until 2.0. A change to pgc's tables raises `FORMAT`
and upgrades them on connect.

From the review of 0.3.1, done: PL/pgSQL that fails every time it runs (a field of `new` the table
does not have) stops the schema commands too, with `-- noqa: plpgsql` to allow it; `status` shows
migrations that ran in part and fails on invalid indexes; `do` blocks are checked.

From the review of 0.3.0, done: PL/pgSQL that PostgreSQL would reject at `create` stops the schema
commands and `apply`; invalid indexes from a failed `concurrently` show in `status` and `drift` and
stop `apply`; `schema diff` shows lock notes; every wrong name in a body is reported; no `assert` in
generated Python.

From the review of 0.2.0, done: `pgc check` finds generated code that is out of date or stale
(`query go --check`, `query py --check`); `apply` checks drift and roles before it writes a
migration; drift's SQL has no `set search_path` from pg_dump; one bad query no longer hides the
errors of the others in its file; messages about a whole file carry it as a JSON field, and `fmt`
takes `--format json`.

Not taken:
- a `:onerequired` return kind: inferring the queries that always return a row covers it;
- `pgc schema rehash`: `down --discard` covers editing an applied migration in development;
- `--unsafe-fixes` for type rules such as `timestamp` to `timestamptz`: such a change is not a fix
  but a change of meaning (Python gets aware datetimes instead of naive ones), and the migration it
  leads to already warns and waits for a review. A person makes it, with the rule's explanation.

### Later

- **More extensions**, as people need them: each is an entry in `src/schema/extensions.rs`, the
  types of its functions in `query::functions::extension_call`, and its operators in
  `query::extension_binary`.
- **PostgreSQL versions**: pgc follows PostgreSQL 18. Later: a target version, for syntax and for
  what migrations may use.
- A lint rule for writes (`insert`, `update`, `delete`) in `stable` or `immutable` functions,
  which PostgreSQL allows to be created and refuses when they run.
- **Safer migrations**, the rest: `pgc lint` rules for hand-written migrations, with the same
  checks as the notes of `schema gen` (`src/schema/locks.rs`).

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
