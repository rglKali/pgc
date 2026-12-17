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
  `db/migrations/`, `db/queries/`, and the generated `db/queries.go` or `db/queries.py`.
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

### From an outside DX review (pgc 0.1.0)

An agent used pgc end to end on a real project and broke it on purpose. What we take from it, most
important first:

- **Bugs in query codegen.**
  - A column without an alias is named `?column?` by PostgreSQL, and its trailing `?` is read as the
    "may be NULL" override: `select 1` gives a column `?column` that may be NULL. Name such columns
    `column` (or require an alias), and only read `!`/`?` from aliases the user wrote.
  - Python writes `int | None | None` for a `:one` query whose single column may be NULL.
  - `:one` cannot tell "no row" from "a NULL value", and always returns an optional. Infer the
    queries that always return exactly one row (an aggregate without `group by`, `insert ... returning`
    without `on conflict do nothing` or a `where`) and return a plain value for them.
- **The review gate on data loss.** `apply` stops when a generated migration has warnings, but running
  it again goes through, which is the natural retry for an agent. Write a `-- pgc:review` line into
  such files, and refuse to apply until a person deletes it.
- **`apply` generating migrations** is handy locally, but in CI or production a migration nobody
  reviewed could run. Add `--no-generate`, and do not generate when `CI` is set.
- **Settings flags on commands that ignore them.** `--db` is global, so `pgc schema diff --db ...`
  looks as if it compared with the database. Show and accept each setting only on the commands that
  use it.
- **`status` with an edited migration** prints only the error. Show the whole status and mark the file.
- **Output for programs.** `--format json` for `query check`, `lint`, `schema status`, `schema drift` and
  the warnings of `diff`/`gen`. Report every error in one run (query check stops at the first).
- **`pgc check`**: one command for CI, hooks and agents: `schema check`, `query check`, `lint` and
  `fmt --check`.
- **Lint rules**: a foreign key whose column type differs from the key it references (`int` pointing
  at `bigint`); the placeholder doc comment that `pgc query new` writes, left unchanged.
- **Shorter output**: `apply --dry-run` lists the pending migrations; `--sql` prints their text.
- **Grants**: `grant`/`revoke` are ignored today, while policies are modelled.
- **Smaller**: shell completions (`pgc completions zsh`), "did you mean" for misspelled names,
  `--unsafe-fixes` for lint fixes that are only safe for tables no migration has created yet (such
  as `timestamp` to `timestamptz`).

Not taken: a `:onerequired` return kind (inference covers it), and `pgc schema rehash` (`down
--discard` covers editing an applied migration in development).

### Later

- **Extensions**: types and functions from extensions, at least `ltree` and `uuid-ossp`. Today their
  types are kept as written, with a warning.
- **Triggers and PL/pgSQL**: triggers and the PL/pgSQL functions they call, when the functions are
  defined in the schema files. Functions in C or from elsewhere are out of scope.
- **PostgreSQL versions**: pgc follows PostgreSQL 18. Later: a target version, for syntax and for
  what migrations may use.
- **Safer migrations.** Migrations are generated, so safety belongs mostly in `schema gen`: choose
  forms that take light locks, and warn where it cannot. Examples:
  - `create index concurrently` in a `-- pgc:no-transaction` migration;
  - constraints added `not valid`, then validated;
  - warnings for changes that rewrite or lock a large table.

  Hand-edited migrations could get the same checks from `pgc lint`.
- **Formatter polish**: a short parenthesised list at the end of a long line breaks onto its own lines,
  as in `for values in (\n    '[0,1)'\n)`. Keeping short lists together would read better.

## Known gaps

- Partitions' copies of a parent's index or constraint keep the names PostgreSQL gives them. pgc does not
  model custom names for them (pg_dump writes them when a table was attached with its own index). A
  parent index made `on only` and left invalid on purpose is not modelled either. See
  `tests/pg/regression.known`.
- `pgc schema drift` without a record compares a dump with the replayed migrations, and shows
  differences that are only spelling: views whose tables are not qualified with their schema, the
  `with no data` that pg_dump writes on every materialized view, collations, extension types and
  comments. `--accept` records the database as it is.
- Removing or reordering enum values needs a new type, which pgc leaves to the user, with a warning.
