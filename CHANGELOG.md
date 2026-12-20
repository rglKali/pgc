# Changelog

What changed in each release of pgc, starting from 1.0.0. pgc follows semantic versioning, as the
README's "Stability" says: generated code, `pgc fmt` output, the SQL `schema gen` writes and the
skill's text change only in a minor release. A minor release also needs the pin in `pgc.toml`
changed; "Upgrading" says what else to do.

## 1.3.0 (2026-12-20)

### Added

- **Binaries for each release**, on GitHub: Linux (x86_64 and arm64, static), macOS (Apple silicon
  and Intel) and Windows (x86_64), with their SHA-256 sums. Installing pgc no longer needs Rust.
- pgc is under the MIT license.

### Fixed

- **The cast that pgc suggests for a function it does not know now works.** For a PostgreSQL function
  pgc has no type for, the error said to add a cast, such as `pg_get_serial_sequence(...)::text`,
  and gave the same error with the cast. A cast directly on the call now gives the function its
  type, as a value that may be NULL (end the alias with `!` if it cannot be). The same fix lets the
  functions of extensions pgc does not know be used with a cast, as the README says.
- **`!` and `?` at the end of an alias are no longer sent to PostgreSQL.** `as "total!"` named the
  column `total!` in the results. Code read columns by position, so it worked, except where the
  marked column was named again: an alias marked in a CTE or a subquery made SQL that PostgreSQL
  refuses (`column "total" does not exist`). Generated code now sends `as "total"`.
- **`foreign-key-index` no longer counts a partial index.** The check PostgreSQL runs on each delete
  from the referenced table can use a partial index only when its condition is that the foreign
  key's columns are not null. With any other condition, the delete scans the whole referencing
  table, and the rule now says so.

### Changed

- A function that is neither one of PostgreSQL's nor defined in the schema files is reported as
  such, with "did you mean" for a misspelled name. It was reported as a function pgc does not know
  the type of, with the advice to add a cast.
- `pg_get_serial_sequence` is typed, as text that may be NULL: it needs no cast.

### Upgrading

Change the pin, then run `pgc query go`, `py` or `ts`: the SQL in generated code changes where
aliases end in `!` or `?`. `pgc lint` may now report foreign keys that only a partial index
covered; those deletes scanned the table, so the finding is real.

## 1.2.0 (2026-12-20)

### Added

- **`pgc skill`** prints a SKILL.md that tells AI agents how to work with pgc: where things are, the
  loop of changing the schema, and what not to do without the person, such as editing a migration
  a database has run, deleting `-- pgc:review` before the warnings were read, or running `apply`
  on a database nobody named. `--write` puts it in `.claude/skills/pgc/SKILL.md`, next to
  `pgc.toml`, where Claude Code loads it; `--out` writes it elsewhere, for other agents. A file pgc
  did not write is never touched.
- `pgc check` fails when a skill that pgc wrote is out of date, as after an upgrade.
- `pgc init` mentions `pgc skill`.

### Changed

- `--help` keeps to the reference. `pgc --help` is 59 lines instead of 91: the project layout, the
  usual loop and the full stability text are in the README. `pgc schema --help` leaves the list of
  hand-written migrations to the README and the skill; `pgc query go`, `py` and `ts` keep the
  transaction rule without the long examples.

### Upgrading

Change the pin. If the project has a skill, run `pgc skill --write`.

## 1.1.0 (2026-12-18)

### Added

- **`pgc query ts`** writes TypeScript for node-postgres (`pg`): a module per query file, with an
  async function per query and an interface per result row, and `pgc.ts` with what they share.
  The code needs only `pg`, not even its types, and passes `tsc` with every strict option and
  Prettier. Each query asks `pg` for PostgreSQL's text and reads every column by its type, so
  `pg`'s global parsers, which give local-time dates and unparsed arrays of enums, are not used.
  `int8` is `bigint`, `numeric` a string that keeps every digit, `timestamptz` a `Date`; `date`,
  `timestamp`, `time` and `interval` are strings, as PostgreSQL writes them. `pgc check`,
  `--check`, `[query.ts] out` and `PGC_TS_OUT` cover it, as for Go and Python.

### Fixed

- **Python:** a call too long for one line after `r = ` was indented as if it started at the
  beginning of the line, so `ruff format` changed the generated code.

### Upgrading

Change the pin, then run `pgc query py`, where the project has Python: some long calls are laid
out again.

## 1.0.0 (2026-12-18)

The first stable release. What 1.x keeps is in the README's "Stability".

### Added

- `pgc.toml` pins the release a project uses (`pgc = "1.0"`, written by `pgc init`). Other releases
  refuse to run and say which to install, so that two people do not regenerate each other's code
  back and forth. Generated files name the release that made them in their first line.
- `pgc.meta` records the format of pgc's own tables in the database, and is checked on every
  connection: a later release can change them, and an older pgc refuses a database that a newer
  one upgraded.
- `pgc schema new NAME` starts an empty migration for what `gen` cannot know, such as a change to
  data. The README's "Writing migrations by hand" says when to write one.

### Fixed

- PL/pgSQL bodies may start with `#variable_conflict`, `#print_strict_params` and `#option`, as
  PostgreSQL allows. They were refused, which stopped `schema check` and `apply`.
  `#variable_conflict use_column` or `use_variable` now decides what a name that is both a column
  and a variable means.
