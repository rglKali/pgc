# Changelog

What changed in each release of pgc, starting from 0.4.0. pgc is 0.x, as the README's "Stability"
says: a minor release may change anything, and says here what a project must do to upgrade; a patch
only fixes bugs, and changes none of what pgc writes.

## Unreleased

### Fixed

- **`schema gen` dropped tables and functions in an order PostgreSQL refuses**, so the migration
  (most often a `.down.sql`) failed with "cannot drop ... because other objects depend on it":
  a function before the table whose trigger or policy uses it, when the function was made after
  the table, and in turn a table before a function that takes or returns its row. Drops now
  follow what each object needs: the table goes before the functions of its triggers and
  policies, and after the functions that use its row. Migrations already written keep their
  order: move their drops by hand.

## 0.5.0: 2026-12-20

### Added

- **LISTEN and NOTIFY.** `notify`, `listen` and `unlisten` are parsed, formatted and linted, in
  schema files, migrations and PL/pgSQL bodies; they were refused as "not supported yet".
  `notify channel, 'payload'` and `select pg_notify('channel', @payload)` are `:exec` queries
  (`pg_notify` is typed: two text parameters, and void). `listen channel` is a new kind of query,
  `:listen`, whose function listens on a connection of its own, never a pool, and returns `stop`:
  Go takes a `*pgx.Conn`, with a constant for the channel, to tell its notifications on
  `WaitForNotification`; Python takes an asyncpg connection and TypeScript a `pg` Client, and call a
  handler with each payload. pgc warns about a channel that a query listens on and nothing in the
  schema files or the queries notifies, such as `listen Jobs`, which is `jobs`, against
  `pg_notify('Jobs', ...)`. `pgc query check --format json` gives each query's `channel`.

### Fixed

- **Python**: a query that ends with a quoted name, such as `select 1 as "One"`, made a string
  that Python cannot read (`"""..."One""""`). It is now written over lines.
- **The columns of `:exec` and `:execrows` queries need no type in the generated code**, as it never
  reads them: `select pg_advisory_lock(1)` was refused, for want of a Go, Python or TypeScript type
  for void.

### Upgrading

Set `pgc = "0.5"` in `pgc.toml`, then run `pgc query go`, `py` or `ts`, and `pgc skill --write` if
the project has a skill: its text names `:listen`. Each generated file names 0.5 in its first line;
otherwise generated code changes only for a Python query that ends with a quoted name, unless a query
listens.

## 0.4.0: 2026-12-20

pgc was released as 1.0.0 to 1.3.0, and went back to 0.x to be tried on real projects first. Those
releases were withdrawn; what they had is here.

### Added

- **`pgc query ts`** writes TypeScript for node-postgres (`pg`): a module per query file, with an
  async function per query and an interface per result row, and `pgc.ts` with what they share.
  The code needs only `pg`, not even its types, and passes `tsc` with every strict option and
  Prettier. Each query asks `pg` for PostgreSQL's text and reads every column by its type, so
  `pg`'s global parsers, which give local-time dates and unparsed arrays of enums, are not used.
  `int8` is `bigint`, `numeric` a string that keeps every digit, `timestamptz` a `Date`; `date`,
  `timestamp`, `time` and `interval` are strings, as PostgreSQL writes them. `pgc check`,
  `--check`, `[query.ts] out` and `PGC_TS_OUT` cover it, as for Go and Python.
- **`pgc skill`** prints a SKILL.md that tells AI agents how to work with pgc: where things are, the
  loop of changing the schema, and what not to do without the person, such as editing a migration
  a database has run, deleting `-- pgc:review` before the warnings were read, or running `apply`
  on a database nobody named. `--write` puts it in `.claude/skills/pgc/SKILL.md`, next to
  `pgc.toml`, where Claude Code loads it; `--out` writes it elsewhere, for other agents. A file pgc
  did not write is never touched. `pgc check` fails when a skill pgc wrote is out of date.
- **`pgc schema new NAME`** starts an empty migration for what `gen` cannot know, such as a change
  to data. The README's "Writing migrations by hand" says when to write one.
- **The release pin**: `pgc.toml` names the release a project uses (`pgc = "0.4"`, written by
  `pgc init`). Other releases refuse to run and say which to install, so that two people do not
  regenerate each other's code back and forth. Generated files name the release that made them in
  their first line.
- **`pgc.meta`** records the format of pgc's own tables in the database, and is checked on every
  connection: a later release can change them, and an older pgc refuses a database that a newer
  one upgraded.
- A release workflow that builds binaries for Linux, macOS and Windows, for each tag. pgc has no
  tags until 1.0: install from source for now.
- pgc is under the MIT license.

### Fixed

- **PL/pgSQL directives**: bodies may start with `#variable_conflict`, `#print_strict_params` and
  `#option`, as PostgreSQL allows. They were refused, which stopped `schema check` and `apply`.
  `#variable_conflict use_column` or `use_variable` now decides what a name that is both a column
  and a variable means.
- **The cast that pgc suggests for a function it does not know now works.** For a PostgreSQL
  function pgc has no type for, the error said to add a cast, such as
  `pg_get_serial_sequence(...)::text`, and gave the same error with the cast. A cast directly on the
  call now gives the function its type, as a value that may be NULL (end the alias with `!` if it
  cannot be). The same fix lets the functions of extensions pgc does not know be used with a cast.
- **`!` and `?` at the end of an alias are no longer sent to PostgreSQL.** `as "total!"` named the
  column `total!`. Code read columns by position, so it worked, except where the marked column was
  named again: an alias marked in a CTE or a subquery made SQL that PostgreSQL refuses
  (`column "total" does not exist`). Generated code now sends `as total`, with quotes only where
  the name needs them, as the `needless-quotes` rule has it.
- **`foreign-key-index` no longer counts a partial index.** The check PostgreSQL runs on each delete
  from the referenced table can use a partial index only when its condition is that the foreign
  key's columns are not null. With any other condition, the delete scans the whole referencing
  table.
- **A parameter used as two types is refused, as PostgreSQL refuses it.** In `set status =
  @status, done_at = case when @status = 'done' ...`, pgc typed `@status` as the enum from the
  assignment, and `pgc query check` passed. PostgreSQL types a parameter at its first use, in its
  own order (the select list before `where`; `where` and `returning` before `set`; a parameter
  assigned as it is last), and `@status = 'done'` makes it text: preparing the query failed with
  "inconsistent types deduced for parameter". pgc now types parameters in the same order, and
  says where to cast: `@status::public.status`. A comparison of two untyped values is text, as in
  PostgreSQL.
- **Python**: a call too long for one line after `r = ` was indented as if it started at the
  beginning of the line, so `ruff format` changed the generated code.

### Changed

- A function that is neither one of PostgreSQL's nor defined in the schema files is reported as
  such, with "did you mean" for a misspelled name. It was reported as a function pgc does not know
  the type of, with the advice to add a cast.
- `pg_get_serial_sequence` is typed, as text that may be NULL: it needs no cast.
- `pgc query check --format json` gives each query's `sql`, as generated code sends it.
- `--help` keeps to the reference: the project layout, the usual loop and the stability rules are
  in the README, and the way of working is in the skill.

### Upgrading

From 0.3.x, or from a 1.x pin: set `pgc = "0.4"` in `pgc.toml`, then run `pgc query go`, `py` or
`ts`, and `pgc skill --write` if the project has a skill. `pgc lint` may now report foreign keys
that only a partial index covered; those deletes scanned the table, so the finding is real.
