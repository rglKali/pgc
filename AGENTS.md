# Working on pgc

pgc is one binary for PostgreSQL: declarative schema management with generated migrations, typed query
codegen for Go (pgx/v5) and Python (asyncpg), and a formatter and linter. [README.md](README.md) shows it
from the user's side. This file is for whoever changes it.

## Principles

- **The CLI is the product.** The parser, model and diff exist to serve the commands. Every command and
  option has `--help` that a person or an agent can act on without other docs; keep it that way, and
  update the help when behaviour changes.
- **Offline.** No command needs a database except `schema apply`, `schema status` and `schema down`.
  Never use a database to analyse queries, infer types or diff schemas: everything comes from parsing
  and the schema model.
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
are what runs everywhere. The first three items cover what comparing with a live database would do
better, without giving that up.

- **`pgc schema squash`**: a schema that changes with nearly every commit gathers hundreds of
  migrations. squash replaces the old ones with one baseline migration rendered from the model. It
  needs:
  - a choice of which migrations to squash (`--through VERSION`), never ones some database may not
    have run yet;
  - a baseline that names the migrations it replaces, so that `apply` treats a database that ran all
    of them as having run the baseline, and runs the baseline on a new database;
  - down files across the squashed range dropped, as the baseline's down undoes everything.
- **`pgc schema drift`**: reads a live database with `pg_dump --schema-only`, parses it with pgc's own
  parser, and reports where the database differs from what its applied migrations make, such as an
  `alter table` someone ran by hand. Read-only.
- **`pgc schema push`**: for throwaway development databases. It diffs the schema file against the live
  database and runs the result, with no migration file. It refuses a database that has
  `pgc.migrations` records, so that it can never touch a real environment.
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
- Removing or reordering enum values needs a new type, which pgc leaves to the user, with a warning.
