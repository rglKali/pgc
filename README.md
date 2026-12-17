# pgc

PostgreSQL schemas as code, and typed code from SQL queries, in one binary.

- **Declarative schema management.** You describe the schema as it should be, in plain SQL files of
  `create` statements. pgc works out the migrations that get a database there, writes them as SQL for
  you to review (with a down file that undoes each), and runs them.
- **Typed queries.** You write SQL queries in `.sql` files. pgc writes typed functions for them: Go for
  [pgx/v5](https://github.com/jackc/pgx), Python for [asyncpg](https://github.com/MagicStack/asyncpg).
- **Formatting and linting.** `pgc fmt` formats SQL files, `pgc lint` finds likely mistakes. No Python
  and no plugins.

pgc works **offline**. It parses SQL with its own PostgreSQL 18 parser and keeps a model of the schema,
so diffs, codegen, formatting and linting need no database. A database is used only to apply
migrations.

## Install

```sh
cargo install --path .
```

## Quick start

```sh
pgc init                  # pgc.toml, schema/, migrations/, queries/
$EDITOR schema/users.sql  # describe the schema
pgc schema diff           # the SQL that would get there
pgc schema gen            # write it as a migration to review
pgc schema apply          # run new migrations (needs --db or PGC_DATABASE_URL)
pgc query go              # Go for the queries (or: pgc query py)
pgc fmt && pgc lint       # format the SQL files, and check them
```

Every command and option is explained in `pgc --help` and `pgc <command> --help`.

## Schema and migrations

```sql
-- schema/users.sql
create table users (
    id bigint generated always as identity primary key,
    email text not null unique,
    name text,
    created_at timestamptz not null default now()
);
```

The schema files are the source of truth. The migrations are what gets a database there: replayed one
after the other, they must make exactly the schema the files describe.

| Command | What it does | Database |
| --- | --- | --- |
| `pgc schema diff` | Prints the SQL the migrations are missing | no |
| `pgc schema gen [name]` | Writes it to `migrations/<time>_<name>.up.sql`, with a `.down.sql` that undoes it | no |
| `pgc schema check` | Fails unless the migrations make exactly the schema, and each down file undoes its up file (for CI) | no |
| `pgc schema show [--sql]` | Summarises the schema, or prints it as one script | no |
| `pgc schema apply` | Runs the migrations the database has not run (generating one first if needed) | yes |
| `pgc schema status` | Shows what is left to do | optional |
| `pgc schema down` | Undoes the newest migrations with their down files | yes |

Generated migrations are plain SQL in your configured style. Changes that lose data, and changes pgc
cannot do safely by itself, come with warnings in the file and on the terminal. `apply` stops for a
review when there are any.

Each migration runs in a transaction, unless its first line is `-- pgc:no-transaction`. The database
records what it has run in `pgc.migrations`, with a checksum: an applied migration must not change.

To redo the newest migration on your own database while developing:

```sh
pgc schema down --discard   # undo it, and delete its files
$EDITOR schema/users.sql
pgc schema apply            # generate it again, and run it
```

## Queries

```sql
-- queries/users.sql

-- name: GetUser :one
-- GetUser finds a user by email.
select id, email, name from users where email = @email;

-- name: CreateUser :one
insert into users (email, name) values (@email, @name) returning id;
```

`:one`, `:many`, `:exec` and `:execrows` say what a query returns. Parameters are `@name` (or `$1`).
Types come from the schema files: `email = @email` makes `@email` the type of `users.email`. Columns
that can be NULL become pointers in Go and `| None` in Python.

```go
// pgc query go
func (q *Queries) GetUser(ctx context.Context, email string) (GetUserRow, error)
```

```python
# pgc query py
async def get_user(conn: Connection, *, email: str) -> GetUserRow | None: ...
```

`pgc query check` shows what pgc inferred for each query, and `pgc query new` starts a new one. See
`pgc query --help` for casts, nullability overrides and the rest.

## Formatting

`pgc fmt` formats the schema and query files in place; `pgc fmt --check` only reports, for CI;
`pgc fmt -` formats standard input.

- Keywords are lower case by default (`[format] keywords = "upper"` for upper case). Names, types and
  functions are lower case; quoted names are kept as written.
- A statement that fits in the width (88 by default) stays on one line. A longer one breaks at its
  clauses, then one item per line.
- Comments and blank lines are kept. pgc checks that the statements are unchanged before it writes.
- Migrations are never reformatted, as that would change their checksums.

## Linting

`pgc lint` checks the schema and query files. `pgc lint --rules` lists the rules, and
`pgc lint --explain RULE` says why one matters. `pgc lint --fix` applies the safe fixes.

| Rules | |
| --- | --- |
| Queries | `null-comparison`, `not-in-subquery`, `limit-without-order` |
| Aliases and names | `implicit-alias`, `unused-alias`, `needless-quotes`, `quoted-name` |
| Types ([Don't Do This](https://wiki.postgresql.org/wiki/Don't_Do_This)) | `prefer-timestamptz`, `prefer-text`, `prefer-jsonb`, `prefer-identity`, `prefer-bigint-key`, `no-money` |
| Schema | `primary-key`, `foreign-key-index` |

Silence a finding with `-- noqa` or `-- noqa: rule` on its line, or a rule with `[lint] ignore` in
`pgc.toml`.

## Settings

Settings come from flags, then `PGC_*` environment variables, then `pgc.toml` (found in the current
directory or above), then defaults. `pgc init` writes a commented `pgc.toml`, and `pgc --help` lists
every setting. The database URL is best given as `PGC_DATABASE_URL` or `DATABASE_URL`, to keep
passwords out of the file.

## Limits

pgc models what schemas usually hold: tables, columns, constraints, indexes, views, materialized views,
sequences, types, domains, functions, triggers, policies, comments, schemas and partitions. Statements
it does not model are listed (`-v`) and ignored, not guessed at. Some changes are left for you to write,
with a warning that says so: for example, removing values from an enum.

See [AGENTS.md](AGENTS.md) for how pgc is built, and the roadmap.
