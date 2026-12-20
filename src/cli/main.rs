//! The `pgc` command: PostgreSQL schemas as code, and typed code from SQL
//! queries.

mod config;
mod input;
mod query;
mod report;
mod schema;
mod skill;
mod tidy;

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, CommandFactory, Parser, Subcommand};

use config::{Config, Overrides};
use report::Reporter;

const ABOUT: &str = "PostgreSQL schemas as code, and typed code from SQL queries";

const LONG_ABOUT: &str = "\
PostgreSQL schemas as code, and typed code from SQL queries.

You describe the schema as it should be, in plain SQL files of CREATE
statements. pgc works out the migrations that get a database there, and runs
them. From SQL queries, it writes typed functions for Go (pgx/v5), Python
(asyncpg) and TypeScript (node-postgres).";

const AFTER_LONG_HELP: &str = "\
Settings come from flags, then environment variables, then pgc.toml (looked
for in the current directory and those above it), then defaults. Each command
takes only the flags it uses: --db only on those that connect.

  --schema       PGC_SCHEMA        [schema] path         default: db/schema.sql
  --migrations   PGC_MIGRATIONS    [schema] migrations   default: db/migrations
  --db           PGC_DATABASE_URL  [database] url        also read: DATABASE_URL
  --queries      PGC_QUERIES       [query] dir           default: db/queries
  --out          PGC_GO_OUT        [query.go] out        default: db
  --package      PGC_GO_PACKAGE    [query.go] package    default: the out directory's name
  --out          PGC_PY_OUT        [query.py] out        default: db
  --out          PGC_TS_OUT        [query.ts] out        default: db
  --width                          [format] width        default: 88
  --keywords                       [format] keywords     default: lower
  --ignore                         [lint] ignore         default: none
  --config       PGC_CONFIG        the settings file     default: pgc.toml

Output, such as SQL, goes to standard output; errors, warnings and progress to
standard error. The exit status is 0 on success and 1 on any error. `pgc check`,
`query check`, `lint`, `fmt` and `schema diff`, `gen`, `check`, `status` and
`drift` take --format json: one JSON object.

`pgc init` sets up a project. `pgc skill` tells AI agents how to work with
pgc. The README has a tour, and what may change from one release to the next.";

const SCHEMA_LONG_ABOUT: &str = "\
Manage the schema declaratively.

The schema files describe the schema as it should be. The migrations are what
gets a database there: replayed one after the other, they must make exactly the
schema the files describe. `diff`, `gen` and `check` compare the two without a
database. `apply`, `status`, `down`, `drift`, `dev` and `squash` connect to one.

`gen` writes the migrations; `new` starts one for what `gen` cannot know, such
as a change to data. `check` makes sure they still make exactly the schema.";

const SCHEMA_AFTER_LONG_HELP: &str = "\
Examples:
  pgc schema diff                  the SQL the migrations are missing
  pgc schema gen add_orders        write it to db/migrations/<time>_add_orders.up.sql
  pgc schema apply --dry-run       the migrations apply would run (--sql: their SQL)
  pgc schema apply                 generate if needed, then run new migrations
  pgc schema down --discard        undo the newest migration and delete its files
  pgc schema squash                replace the migrations with one baseline
  pgc schema drift                 changes made to the database by hand
  pgc schema dev                   make a development database match the schema
  pgc schema check                 for CI: fail if a migration is missing";

const QUERY_LONG_ABOUT: &str = "\
Write typed functions for SQL queries: Go for pgx/v5, Python for asyncpg,
TypeScript for node-postgres (pg).

Queries live in .sql files in the query directory. Each starts with a line that
names it and says what it returns, then optional comment lines that document
it, then the SQL:

  -- name: GetUser :one
  -- GetUser finds a user by email.
  select id, name from users where email = @email;

What a query returns:

  :one       one row, or none     Go: (Row, error), pgx.ErrNoRows if none
                                  Python: Row | None   TypeScript: Row | null
  :many      any number of rows   Go: ([]Row, error)
                                  Python: list[Row]    TypeScript: Row[]
  :exec      nothing              Go: error
                                  Python: None         TypeScript: void
  :execrows  the number of rows   Go: (int64, error)
             it changed           Python: int          TypeScript: number
  :listen    notifications on     Go: (stop, error)    Python: stop
             a channel            TypeScript: stop

A query with one column returns that column's value rather than a row type,
and needs no name for it. With more, each column needs a name: an expression
such as `count(*) + 1` gets one with `as`.

Some queries always return exactly one row: an aggregate without group by
(`select count(*) from users`), a select without from, and an insert of one
row with returning, unless on conflict can skip it. Their :one functions in
Python and TypeScript return the row itself, not `Row | None` or `Row | null`.
Otherwise, a single column that may be NULL comes in a row type, so that None
or null means \"no row\".

LISTEN and NOTIFY: `notify jobs, 'text'` and `select pg_notify('jobs', @payload)`
are :exec queries; a payload that is a parameter needs pg_notify. `listen jobs`
is a :listen query. Its function listens on a connection of its own, never a
pool, whose connections are shared, and returns stop, which stops listening:

  Go          ListenJobs(ctx, conn *pgx.Conn); conn.WaitForNotification(ctx)
              then waits, and n.Channel == ListenJobsChannel tells its own
  Python      await listen_jobs(conn, handle), with an asyncpg connection;
              handle is async, and gets each payload
  TypeScript  await listenJobs(client, handle), with a Client, or a
              PoolClient kept out of the pool; handle gets each payload

Payloads are text. `listen Jobs` is the channel jobs, as PostgreSQL folds names,
but pg_notify('Jobs', ...) is Jobs: pgc warns about a channel a query listens on
that nothing in the schema files or the queries notifies.

Parameters are written @name, or $1, $2 and so on; not both in one query.

Types come from the schema files alone; no database is used. A parameter takes
the type of what it is compared with or stored in: in `email = @email` it is
the type of the email column. Where nothing says, add a cast: `@since::date`.
Results are typed by their columns, casts, operators and functions; pgc says
where it cannot tell and a cast is needed.

Nullability: columns without NOT NULL, the far side of outer joins, and most
aggregates can be NULL, and are pointers in Go, `| None` in Python and
`| null` in TypeScript. A
parameter can be NULL if it is tested with IS NULL, used in coalesce(), or
stored in a column that allows NULL. To override a result column, end its
alias with ! (never NULL) or ? (may be NULL): `select max(id) as \"top!\"`.";

const QUERY_AFTER_LONG_HELP: &str = "\
Examples:
  pgc query new GetUser          start a query in db/queries/get_user.sql
  pgc query check                show the types pgc works out for each query
  pgc query go                   write db/pgc.go, and db/users.go for users.sql
  pgc query py --out app/db      write app/db/pgc.py, and app/db/users.py
  pgc query ts --out src/db      write src/db/pgc.ts, and src/db/users.ts";

#[derive(Parser)]
#[command(
    name = "pgc",
    version,
    about = ABOUT,
    long_about = LONG_ABOUT,
    after_long_help = AFTER_LONG_HELP,
    max_term_width = 100,
    propagate_version = true,
    subcommand_required = true,
    arg_required_else_help = true,
)]
struct Cli {
    #[command(flatten)]
    global: Global,
    #[command(subcommand)]
    command: Command,
}

#[derive(Args)]
struct Global {
    /// The settings file. By default, pgc.toml in the current directory or the nearest one above.
    #[arg(long, global = true, value_name = "FILE", help_heading = "Settings")]
    config: Option<PathBuf>,
    /// List every statement that was ignored, rather than how many.
    #[arg(short, long, global = true)]
    verbose: bool,
}

// Each setting is a flag only on the commands that use it, so that none is
// accepted and then silently ignored.

#[derive(Args)]
struct SchemaSetting {
    /// The schema: a SQL file, or a directory of them [default: db/schema.sql]
    #[arg(long, value_name = "PATH", help_heading = "Settings")]
    schema: Option<PathBuf>,
}

#[derive(Args)]
struct MigrationsSetting {
    /// The directory of migrations [default: db/migrations]
    #[arg(long, value_name = "DIR", help_heading = "Settings")]
    migrations: Option<PathBuf>,
}

#[derive(Args)]
struct DbSetting {
    /// The database URL, such as postgres://user@localhost/app [default: PGC_DATABASE_URL,
    /// DATABASE_URL or [database] url in pgc.toml]
    #[arg(long = "db", value_name = "URL", help_heading = "Settings")]
    database_url: Option<String>,
}

#[derive(Args)]
struct QueriesSetting {
    /// The directory of query files [default: db/queries]
    #[arg(long, value_name = "DIR", help_heading = "Settings")]
    queries: Option<PathBuf>,
}

impl SchemaSetting {
    fn set(&self, o: &mut Overrides) {
        o.schema.clone_from(&self.schema);
    }
}
impl MigrationsSetting {
    fn set(&self, o: &mut Overrides) {
        o.migrations.clone_from(&self.migrations);
    }
}
impl DbSetting {
    fn set(&self, o: &mut Overrides) {
        o.database_url.clone_from(&self.database_url);
    }
}
impl QueriesSetting {
    fn set(&self, o: &mut Overrides) {
        o.queries.clone_from(&self.queries);
    }
}

#[derive(Args)]
struct Output {
    /// text for people, or json for programs: one object with `ok`, the
    /// result and every message, with its file, line and column.
    #[arg(long, value_enum, default_value = "text", value_name = "FORMAT")]
    format: Format,
}

#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
enum Format {
    Text,
    Json,
}

#[derive(Subcommand)]
enum Command {
    /// Set up a project: pgc.toml, db/schema.sql, db/migrations/ and db/queries/
    #[command(long_about = "\
Set up a project in the current directory: a commented pgc.toml, an empty
db/schema.sql, and the db/migrations/ and db/queries/ directories, or the
paths the settings name instead. Existing files are kept.

pgc.toml pins this release of pgc (`pgc = \"0.5\"`): other releases refuse to
run in the project, so that everyone generates the same code. To upgrade,
change the pin, regenerate the code, and commit both together.")]
    Init {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        migrations_setting: MigrationsSetting,
        #[command(flatten)]
        queries_setting: QueriesSetting,
    },

    /// Manage the schema: see, generate and apply migrations
    #[command(subcommand, long_about = SCHEMA_LONG_ABOUT, after_long_help = SCHEMA_AFTER_LONG_HELP)]
    Schema(SchemaCommand),

    /// Write typed Go, Python or TypeScript functions for SQL queries
    #[command(subcommand, long_about = QUERY_LONG_ABOUT, after_long_help = QUERY_AFTER_LONG_HELP)]
    Query(QueryCommand),

    /// Format SQL files in place
    #[command(
        long_about = "\
Format SQL files in place: the schema and query files, or the files and
directories given. Migrations are left alone, as changing one changes its
checksum.

Each statement stays on one line if it fits. If not, each clause starts a line,
and a clause that does not fit puts its items one per line:

  select
      u.id,
      count(o.id) as orders
  from users as u
  left join orders as o on o.user_id = u.id
  where u.created_at > now() - interval '7 days'
  group by u.id;

Keywords are lower case, or upper case with --keywords upper. Names, types and
functions are lower case, as PostgreSQL reads unquoted names that way anyway.
Comments stay where they are, and so does an empty line wherever there was one.

pgc checks that the formatted file has the same statements as before, and
leaves the file as is otherwise. Files that do not parse are reported and left
as is.",
        after_long_help = "\
Examples:
  pgc fmt                     format the schema and query files
  pgc fmt --check             fail if any would change, for CI
  pgc fmt db/schema.sql       format one file
  pgc fmt - < in.sql          format standard input to standard output"
    )]
    Fmt {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        queries_setting: QueriesSetting,
        /// Files or directories to format, or - to format standard input to standard output
        /// [default: the schema and query directories]
        paths: Vec<PathBuf>,
        /// Change nothing; report the files that would change, and fail if there are any.
        #[arg(long)]
        check: bool,
        /// The line length to keep within [default: 88, or [format] width in pgc.toml]
        #[arg(long, value_name = "COLUMNS")]
        width: Option<usize>,
        /// The case of keywords [default: lower, or [format] keywords in pgc.toml]
        #[arg(long, value_enum, value_name = "CASE")]
        keywords: Option<KeywordCase>,
        #[command(flatten)]
        output: Output,
    },

    /// Find likely mistakes and bad practices in SQL files
    #[command(
        long_about = "\
Find likely mistakes and bad practices in the schema and query files, or in
the files and directories given:

  - queries that do not do what they seem to: `= NULL`, NOT IN with a subquery,
    LIMIT without ORDER BY
  - schema choices to avoid: timestamp without time zone, varchar(n), json,
    serial, money, 4-byte keys, tables without a primary key, foreign keys no
    index starts with
  - PL/pgSQL functions that cannot work: bad syntax, a column, table or field
    of `new` that does not exist, a variable that is also a column, a RAISE
    with the wrong number of values. PostgreSQL finds these only when the
    function runs.
  - aliases without AS or never used, and names that need or have needless quotes

`pgc lint --rules` lists the rules, `pgc lint --explain RULE` says why one
matters. Rules about the schema see all the files together, so an index in
one file counts for a foreign key in another. Migrations are left out.

To allow a finding, end its line with `-- noqa: RULE` (or `-- noqa` for all
rules), or ignore the rule with --ignore or [lint] ignore in pgc.toml.

The exit status is 1 if anything is found.",
        after_long_help = "\
Examples:
  pgc lint                            check the schema and query files
  pgc lint --fix                      also fix what can be fixed safely
  pgc lint --ignore prefer-text       skip a rule
  pgc lint --explain null-comparison  why a rule matters"
    )]
    Lint {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        queries_setting: QueriesSetting,
        /// Files or directories to check, or - for standard input
        /// [default: the schema and query directories]
        paths: Vec<PathBuf>,
        /// Fix what can be fixed, in place, and report the rest.
        #[arg(long)]
        fix: bool,
        /// Rules not to check, separated by commas. Adds to [lint] ignore in pgc.toml.
        #[arg(long, value_name = "RULES")]
        ignore: Vec<String>,
        /// List the rules.
        #[arg(long, conflicts_with_all = ["paths", "fix", "explain", "format"])]
        rules: bool,
        /// Say what a rule finds, why it matters and what to do instead.
        #[arg(long, value_name = "RULE", conflicts_with = "format")]
        explain: Option<String>,
        #[command(flatten)]
        output: Output,
    },

    /// Run every offline check, for CI, hooks and agents
    #[command(
        long_about = "\
Run every check that needs no database, as one command for CI, pre-commit
hooks and agents:

  pgc schema check    the migrations make exactly the schema files
  pgc query check     every query is valid against the schema
  pgc query go/py/ts  the generated code is up to date, if there is any:
    --check           pgc.go, pgc.py or pgc.ts in the out directory
  pgc skill --check   the skill is up to date, if pgc wrote one
  pgc lint            no findings in the schema and query files
  pgc fmt --check     the schema and query files are formatted

Steps for what the project does not have, such as queries, are skipped. All
steps run, whatever fails; the exit status is 1 if any failed.",
        after_long_help = "\
Examples:
  pgc check                   run every check
  pgc check --format json     the same, as one JSON object"
    )]
    Check {
        #[command(flatten)]
        output: Output,
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        migrations_setting: MigrationsSetting,
        #[command(flatten)]
        queries_setting: QueriesSetting,
    },

    /// Print how to work with pgc, for AI agents (SKILL.md)
    #[command(
        long_about = "\
Print a SKILL.md that tells AI agents how to work with pgc: where things are,
the loop of changing the schema, what never to do (edit an applied migration,
delete `-- pgc:review` without the person's agreement, run `apply` on a
database nobody named), queries, and checking. Agents that read skills, such
as Claude Code, load it when a task touches the database. Each command's
--help stays the reference; the skill points to it.

The text comes with this release of pgc. `pgc check` fails when a written one
is out of date, as after an upgrade: write it again.",
        after_long_help = "\
Examples:
  pgc skill                     print it
  pgc skill --write             write .claude/skills/pgc/SKILL.md, next to pgc.toml
  pgc skill --out AGENTS.md     write it elsewhere
  pgc skill --check             fail if the written one is out of date"
    )]
    Skill {
        /// Write it to .claude/skills/pgc/SKILL.md, next to pgc.toml, where Claude Code looks.
        #[arg(long)]
        write: bool,
        /// Write it to this file instead.
        #[arg(long, value_name = "FILE")]
        out: Option<PathBuf>,
        /// Write nothing: fail if the written file is missing or out of date, for CI.
        #[arg(long, conflicts_with = "write")]
        check: bool,
    },

    /// Print a shell completion script
    #[command(long_about = "\
Print a script that completes pgc's commands and options in a shell. Load it
from the shell's startup file:

  bash   echo 'eval \"$(pgc completions bash)\"' >> ~/.bashrc
  zsh    echo 'eval \"$(pgc completions zsh)\"' >> ~/.zshrc
  fish   pgc completions fish > ~/.config/fish/completions/pgc.fish")]
    Completions {
        /// The shell.
        shell: clap_complete::Shell,
    },

    /// Print the syntax tree of SQL, for debugging pgc
    Parse {
        /// Files to read, or - for standard input.
        #[arg(default_value = "-")]
        files: Vec<PathBuf>,
    },
}

#[derive(Subcommand)]
enum SchemaCommand {
    /// Print the SQL that the migrations are missing to make the schema
    #[command(long_about = "\
Print the SQL that the migrations are missing to make the schema: what
`pgc schema gen` would write. Nothing is written and no database is needed.

Objects are changed with ALTER where PostgreSQL can, and dropped and created
again otherwise (views, indexes, constraints, triggers and policies). Changes
that lose data, and changes that must be written by hand, come with warnings.
A renamed column looks like a dropped column and a new one; the warning says
how to make it a rename.")]
    Diff {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        migrations_setting: MigrationsSetting,
        #[command(flatten)]
        output: Output,
    },

    /// Write the SQL that the migrations are missing as a new migration
    #[command(long_about = "\
Write the SQL that the migrations are missing as a new migration: two files,
db/migrations/<version>_<name>.up.sql, which makes the change, and
<version>_<name>.down.sql, which undoes it for `pgc schema down`. The version
is the UTC time, so migrations sort in the order they were made. Warnings,
such as data that would be lost, are written into the files as comments, and
the up file then starts with a `-- pgc:review` line, which must be deleted
before anything applies it. Review and edit both before the migration is applied: once a database has
run it, the up file must not change.

A statement that locks a table that already exists for longer than a moment,
such as building an index or checking every row for a new constraint, gets a
`-- note:` above it: what it blocks, and the lighter way to write it on a
large table, such as `create index concurrently` in a migration of its own.
Notes do not stop the migration: on a small table, the statement is fine.

Prints the path of the up file. Writes nothing when there are no changes.")]
    Gen {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        migrations_setting: MigrationsSetting,
        /// A name for the file, such as add_orders. By default, made from the first change.
        name: Option<String>,
        #[command(flatten)]
        output: Output,
    },

    /// Write an empty migration, for a change to data
    #[command(long_about = "\
Write an empty migration, for a change to data, which the schema files do not
describe: filling a new column from old ones, fixing rows before a new
constraint, the rows of a lookup table. Two files, like those of `pgc schema
gen`: db/migrations/<version>_<name>.up.sql, to write the change in, and
<version>_<name>.down.sql, which undoes it if it can.

It is refused while the schema files have changes that no migration makes:
`pgc schema gen` them first, so that this migration comes after them and sees
their columns. Changes to the schema belong in the schema files, not here:
`pgc schema check` fails if the migrations make another schema.

The up file runs in a transaction. Write SQL, or `do` blocks for loops and
conditions: `pgc schema apply` checks their PL/pgSQL against the schema before
it runs anything. On a large table, fill it in batches, in migrations of their
own, to keep each transaction short.

Prints the path of the up file.")]
    New {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        migrations_setting: MigrationsSetting,
        /// A name for the file, such as backfill_emails.
        name: String,
        #[command(flatten)]
        output: Output,
    },

    /// Run the migrations the database has not run, generating one first if needed
    #[command(long_about = "\
Run the migrations the database has not run yet, in order, each in its own
transaction: all of it, or nothing.

A few statements cannot run in a transaction: create index concurrently,
drop index concurrently, and detach partition concurrently. A migration of
such statements only (and settings such as `set lock_timeout`) runs outside
one, a statement at a time; if one fails, those before it stay done, and the
migration is not recorded, to be fixed and run again. A migration that mixes
them with other statements is refused, by `pgc schema check` too: move them
to a migration of their own.

If the schema files have changes that no migration makes, a migration is
generated first, as `pgc schema gen` would: a convenience for development.
With --no-generate, or when the CI environment variable is set, apply refuses
instead, so that only migrations someone wrote or reviewed run in CI and
production.

A generated migration with warnings, such as data that would be lost, starts
with a `-- pgc:review` line. Nothing applies it until a person has read the
warnings, dealt with them, and deleted that line; `pgc schema check` fails
on it too.

The database records what it has run in the table pgc.migrations. apply
refuses to run if a migration it has run was edited or removed since.

Roles belong to the server, not to the schema, so pgc never creates them. If
the migrations grant to a role, or name one in a policy, that the server does
not have, apply stops before running anything and says how to create it.

apply also stops before running anything if:
  - an index is invalid, left by a `create index concurrently` that failed:
    `if not exists` would take it for done. It says how to drop it.
  - a migration to run has a PL/pgSQL function that cannot work: one that
    PostgreSQL would reject, such as one with a syntax error (migrations
    create functions with `check_function_bodies` off, so PostgreSQL does
    not), or one that fails every time it runs, such as one that sets a
    field of `new` that its table does not have. `-- noqa: plpgsql` on the
    line allows the second kind.")]
    Apply {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        migrations_setting: MigrationsSetting,
        #[command(flatten)]
        db_setting: DbSetting,
        /// List what would be generated and run, without writing or running anything.
        #[arg(long)]
        dry_run: bool,
        /// With --dry-run, print the SQL of each migration instead of its name.
        #[arg(long, requires = "dry_run")]
        sql: bool,
        /// A name for a migration that has to be generated.
        #[arg(long, conflicts_with = "no_generate")]
        name: Option<String>,
        /// Never generate a migration: refuse if the schema files have changes no migration makes.
        /// The default when the CI environment variable is set.
        #[arg(long)]
        no_generate: bool,
    },

    /// Show the schema files, the migrations and the database, and what is left to do
    #[command(long_about = "\
Show the schema files, the migrations and the database, and what is left to
do: changes that need a migration, and migrations that the database has not
run. Without a database, only the files are compared.")]
    Status {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        migrations_setting: MigrationsSetting,
        #[command(flatten)]
        db_setting: DbSetting,
        #[command(flatten)]
        output: Output,
    },

    /// Fail unless the migrations make exactly the schema the files describe
    #[command(long_about = "\
Fail unless the schema files and the migrations load without errors, and the
migrations make exactly the schema the files describe. For CI and pre-commit
hooks. No database is needed. On failure, prints the missing SQL.

Each down file is checked too: run after its up file, it must give back the
schema from before it.")]
    Check {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        migrations_setting: MigrationsSetting,
        #[command(flatten)]
        output: Output,
    },

    /// Find changes made to the database outside its migrations
    #[command(long_about = "\
Find changes made to the database outside its migrations, such as a column
added or an index dropped by hand. Prints the SQL of the changes, and fails if
there are any. Read-only, unless --accept. `pgc schema status` shows the count.

After `pgc schema apply` or `down` change a database, pgc records its schema,
as pg_dump writes it, in the table pgc.snapshots. Drift compares the database
with that record, so it is exact. apply and down also refuse to run on a
database that has drifted, so that hand changes are not taken in silently.

Without a record yet, as for a database migrated before pgc kept one, drift
compares with what the applied migrations make. That is approximate:
PostgreSQL rewrites some expressions, such as adding casts to defaults, which
can show as changes. Once you have checked them, --accept records the
database as it is.

The live schema is read with pg_dump --schema-only, from PostgreSQL's client
tools; set PGC_PG_DUMP to use another pg_dump. Privileges are compared;
owners are not.")]
    Drift {
        #[command(flatten)]
        migrations_setting: MigrationsSetting,
        #[command(flatten)]
        db_setting: DbSetting,
        /// Print the SQL that undoes the changes, instead of the changes.
        #[arg(long, conflicts_with = "accept")]
        revert: bool,
        /// Record the database's schema as it is, so that drift is counted from here.
        #[arg(long)]
        accept: bool,
        #[command(flatten)]
        output: Output,
    },

    /// Make a development database match the schema files, without migrations
    #[command(long_about = "\
Make a development database match the schema files directly: compare its live
schema with the files, and run the difference, in one transaction. No
migration is written; for trying out schema changes before generating one.

Refuses a database that has run migrations (one with pgc.migrations records),
so it cannot touch an environment that migrations manage: use a database of
its own, such as app_dev. pgc creates it if it does not exist, from the
server's postgres database, as createdb would. Changes that lose data, such
as dropping a column, stop it unless --force is given. Like apply, it stops
if the schema grants to roles that the server does not have.

The live schema is read with pg_dump --schema-only, as in `pgc schema drift`.")]
    Dev {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        db_setting: DbSetting,
        /// Print the SQL it would run, without running it.
        #[arg(long)]
        dry_run: bool,
        /// Run even when the changes lose data.
        #[arg(long)]
        force: bool,
    },

    /// Replace the oldest migrations with one baseline migration
    #[command(long_about = "\
Replace the migrations up to --through (by default, all of them) with one
baseline migration: the schema they make, as one script, in
db/migrations/<version>_baseline.up.sql, with the version of the last one it
replaces. Their files are removed; version control keeps them.

A database that ran the old migrations has run the baseline: pgc knows it by
the version of the last one. A new database runs the baseline instead. A
database that ran only some of them cannot use the baseline, so squash only
migrations that every database, such as production, has run. If a database is
set (--db, PGC_DATABASE_URL), squash refuses unless it has run them all.

Statements that are not part of the schema, such as inserts of seed data, are
not in the baseline. They are listed, as warnings and at the end of the
baseline, to add back the ones a new database needs.")]
    Squash {
        #[command(flatten)]
        migrations_setting: MigrationsSetting,
        #[command(flatten)]
        db_setting: DbSetting,
        /// The last migration to squash: its version, or its file name. By default, the newest.
        #[arg(long, value_name = "VERSION")]
        through: Option<String>,
        /// Print the baseline and the files it replaces, without changing anything.
        #[arg(long)]
        dry_run: bool,
    },

    /// Undo the newest migrations the database has run, with their down files
    #[command(long_about = "\
Undo the newest migration the database has run, or the newest --steps of them,
by running their down files, newest first, each in its own transaction.

For development, to redo the newest migration on your own database: run
`pgc schema down --discard`, which also deletes its files, edit the schema
files, and run `pgc schema apply`, which generates it again. Without --discard
the files stay, to be edited by hand or applied again as they are. Do not undo
a migration that other databases have run.

A down file that loses data, such as one that drops a table the up file
created, carries warnings; down stops on them unless --force is given.")]
    Down {
        #[command(flatten)]
        migrations_setting: MigrationsSetting,
        #[command(flatten)]
        db_setting: DbSetting,
        /// How many migrations to undo, newest first.
        #[arg(long, default_value_t = 1, value_name = "N")]
        steps: usize,
        /// Print the down files that would run, without running anything.
        #[arg(long)]
        dry_run: bool,
        /// Delete the files of the migrations undone, to generate them again.
        #[arg(long)]
        discard: bool,
        /// Undo even when the down files warn that data will be lost.
        #[arg(long)]
        force: bool,
    },

    /// Summarise the schema, or print it as one SQL script
    #[command(long_about = "\
Summarise the schema the schema files describe: each schema's tables, views,
types and other objects. With --sql, print it instead as one SQL script that
creates it, in an order that works, with the names PostgreSQL would give
unnamed constraints and indexes.

Other SQL files, or `pg_dump --schema-only` output, can be read instead of the
schema files: give them as arguments.")]
    Show {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        /// Files or directories to read instead of the schema files, or - for standard input.
        paths: Vec<PathBuf>,
        /// Print SQL that creates the schema, instead of a summary.
        #[arg(long)]
        sql: bool,
    },
}

#[derive(Subcommand)]
enum QueryCommand {
    /// Start a new query file, or add a query to one
    #[command(long_about = "\
Write a template query to the query directory, in a file named after it
(GetUser goes in get_user.sql), or add it to the end of --file. Replace its
SQL, then run `pgc query check`.")]
    New {
        #[command(flatten)]
        queries_setting: QueriesSetting,
        /// The query's name, such as GetUser. It names the generated function.
        name: String,
        /// What the query returns. See `pgc query --help`.
        #[arg(long = "returns", value_enum, default_value = "one", value_name = "KIND")]
        kind: NewKind,
        /// The file to add the query to.
        #[arg(long, value_name = "FILE")]
        file: Option<PathBuf>,
    },

    /// Show each query's parameters and result columns, with their types
    #[command(long_about = "\
Check every query against the schema files, and print each query's parameters
and result columns with their types, a ? marking those that can be NULL:

  GetUser :one(@email text) -> id int8, name text?

Fails on any error, as `go`, `py` and `ts` would: for CI and pre-commit hooks. Every
query is checked, and every error reported.")]
    Check {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        queries_setting: QueriesSetting,
        #[command(flatten)]
        output: Output,
    },

    /// Write Go for pgx/v5
    #[command(long_about = "\
Write a Go file for each query file, users.go for users.sql, and pgc.go with
what they share, all in one package. pgc.go has the Queries type, New, and a
string type with constants for each enum used. users.go has a
method of Queries for each of its queries, a struct for each result row, and
an interface Users with its methods, for code that needs only those, and for
fakes in tests.

A query file in a subdirectory gets the directory in its name: admin/stats.sql
makes admin_stats.go. Files that pgc wrote and that no query file makes any
more are removed; files that pgc did not write are never touched.

  q := db.New(pool)              // a *pgxpool.Pool, *pgx.Conn or pgx.Tx
  user, err := q.GetUser(ctx, \"a@example.com\")

In a transaction, run the queries on it: db.New(tx).

Types: integers are int16, int32 and int64; text is string; timestamps and
dates are time.Time; uuid is uuid.UUID (github.com/google/uuid); numeric,
interval and time are pgtype's; json and jsonb are []byte; arrays are slices.
Values that can be NULL are pointers, except slices, []byte and pgtype values,
which have a NULL of their own.

Extension types: citext and ltree are string; hstore is pgtype.Hstore, which
pgx must be told about, once per connection (as in pgxpool's AfterConnect):

  var oid uint32
  err := conn.QueryRow(ctx, \"select 'hstore'::regtype::oid\").Scan(&oid)
  conn.TypeMap().RegisterType(&pgtype.Type{Name: \"hstore\", OID: oid, Codec: pgtype.HstoreCodec{}})")]
    Go {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        queries_setting: QueriesSetting,
        /// The directory of the package to write [default: db]
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// The Go package name [default: the package of pgc.go, or the out directory's name]
        #[arg(long, value_name = "NAME")]
        package: Option<String>,
        /// Write nothing: fail if the files are not as this would write them, for CI.
        #[arg(long)]
        check: bool,
    },

    /// Write Python for asyncpg
    #[command(long_about = "\
Write a Python module for each query file, users.py for users.sql, and pgc.py
with what they share: the Connection type and an enum.StrEnum for each enum
used. users.py has an async function for each of its queries, and a frozen
dataclass for each result row. Needs Python 3.11.

  from db import users
  user = await users.get_user(conn, email=\"a@example.com\")

A query file in a subdirectory makes a module in a subpackage: admin/stats.sql
makes admin/stats.py. Files that pgc wrote and that no query file makes any
more are removed; files that pgc did not write are never touched.

The first argument is an asyncpg connection or pool; parameters are keyword
arguments. In a transaction, pass the connection that runs it, not the pool,
which would run each call on another connection, outside the transaction.

Types: integers are int, numeric is decimal.Decimal, timestamps are
datetime.datetime, uuid is uuid.UUID, json and jsonb are str (asyncpg's
default), arrays are lists. Values that can be NULL are `T | None`.
Extension types: citext and ltree are str; hstore is dict[str, str | None],
which asyncpg must be told about, once per connection (as in a pool's init):

  await conn.set_builtin_type_codec(\"hstore\", codec_name=\"pg_contrib.hstore\")

The code passes ruff and ty. For type checkers to know asyncpg's own types,
install asyncpg-stubs next to asyncpg.")]
    Py {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        queries_setting: QueriesSetting,
        /// The directory of the package to write [default: db]
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// Write nothing: fail if the files are not as this would write them, for CI.
        #[arg(long)]
        check: bool,
    },

    /// Write TypeScript for node-postgres (pg)
    #[command(long_about = "\
Write a TypeScript module for each query file, users.ts for users.sql, and
pgc.ts with what they share: the Queryable type, the functions that read
values, and a string union type for each enum used. users.ts has an async
function for each of its queries, and an interface for each result row.
Imports end in .js, as tsc and bundlers want: `import * as pgc from
\"./pgc.js\"`. The code needs no package of its own, not even pg's types.

  import * as users from \"./db/users.js\";
  const user = await users.getUser(pool, { email: \"a@example.com\" });

A query file in a subdirectory makes a module in a subdirectory: admin/stats.sql
makes admin/stats.ts. Files that pgc wrote and that no query file makes any
more are removed; files that pgc did not write are never touched.

The first argument is a pg Pool, Client or PoolClient; parameters are one
object. In a transaction, pass the client that runs it (from pool.connect()),
not the pool, which would run each call on another connection, outside the
transaction.

Types: int8 is bigint (a parameter also takes a number); other integers and
floats are number; numeric is string, which keeps every digit; timestamptz is
Date (to the millisecond); timestamp, date, time and interval are strings, as
PostgreSQL writes them, since a Date would shift them to the local time zone;
json and jsonb are unknown, parsed; bytea is Uint8Array; uuid is string;
arrays are arrays. Values that can be NULL are `T | null`. Extension types:
citext and ltree are string; hstore is Record<string, string | null>.

pg is told to give every value as text, with each query (pgc.types), and the
generated code reads it by its type: pg's global type parsers are not used,
and need not be set. Values come with DateStyle ISO, PostgreSQL's default.")]
    Ts {
        #[command(flatten)]
        schema_setting: SchemaSetting,
        #[command(flatten)]
        queries_setting: QueriesSetting,
        /// The directory to write [default: db]
        #[arg(long, value_name = "DIR")]
        out: Option<PathBuf>,
        /// Write nothing: fail if the files are not as this would write them, for CI.
        #[arg(long)]
        check: bool,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum KeywordCase {
    /// select, from, where
    Lower,
    /// SELECT, FROM, WHERE
    Upper,
}

#[derive(Clone, Copy, clap::ValueEnum)]
enum NewKind {
    /// One row, or none
    One,
    /// Any number of rows
    Many,
    /// Nothing
    Exec,
    /// The number of rows changed
    Execrows,
    /// Notifications on a channel
    Listen,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let mut reporter = Reporter::new();
    let global = cli.global;
    let mut overrides = Overrides { config: global.config, ..Overrides::default() };
    settings(&cli.command, &mut overrides);
    let verbose = global.verbose;
    let format = match &cli.command {
        Command::Lint { output, .. }
        | Command::Check { output, .. }
        | Command::Fmt { output, .. }
        | Command::Schema(
            SchemaCommand::Diff { output, .. }
            | SchemaCommand::Gen { output, .. }
            | SchemaCommand::New { output, .. }
            | SchemaCommand::Status { output, .. }
            | SchemaCommand::Check { output, .. }
            | SchemaCommand::Drift { output, .. },
        )
        | Command::Query(QueryCommand::Check { output, .. }) => output.format,
        _ => Format::Text,
    };
    if format == Format::Json {
        reporter.use_json();
    }
    let output = match cli.command {
        Command::Completions { shell } => {
            let mut out = Vec::new();
            clap_complete::generate(shell, &mut Cli::command(), "pgc", &mut out);
            Some(String::from_utf8_lossy(&out).into_owned())
        }
        Command::Parse { files, .. } => {
            each_file(&files, &mut reporter, |statements| format!("{statements:#?}\n"))
        }
        command => match Config::load(&overrides) {
            Err(error) => {
                reporter.error(&error);
                None
            }
            Ok(config) => match command {
                Command::Init { .. } => schema::init(&config, &mut reporter),
                Command::Skill { write, out, check } => {
                    skill::skill(&config, write, out, check, &mut reporter)
                }
                Command::Schema(command) => match command {
                    SchemaCommand::Diff { .. } => schema::diff(&config, verbose, &mut reporter),
                    SchemaCommand::Gen { name, .. } => {
                        schema::generate(&config, name.as_deref(), verbose, &mut reporter)
                    }
                    SchemaCommand::New { name, .. } => {
                        schema::new_migration(&config, &name, verbose, &mut reporter)
                    }
                    SchemaCommand::Apply { dry_run, sql, name, no_generate, .. } => {
                        let in_ci =
                            std::env::var("CI").is_ok_and(|v| !matches!(v.as_str(), "" | "0" | "false"));
                        let options = schema::ApplyOptions {
                            name: name.as_deref(),
                            dry_run,
                            sql,
                            generate: !no_generate && !in_ci,
                            verbose,
                        };
                        schema::apply(&config, &options, &mut reporter)
                    }
                    SchemaCommand::Status { .. } => schema::status(&config, verbose, &mut reporter),
                    SchemaCommand::Check { .. } => schema::check(&config, verbose, &mut reporter),
                    SchemaCommand::Drift { revert, accept, .. } => {
                        schema::drift(&config, &schema::DriftOptions { revert, accept }, &mut reporter)
                    }
                    SchemaCommand::Dev { dry_run, force, .. } => {
                        let options = schema::DevOptions { dry_run, force, verbose };
                        schema::dev(&config, &options, &mut reporter)
                    }
                    SchemaCommand::Squash { through, dry_run, .. } => {
                        let options = schema::SquashOptions { through: through.as_deref(), dry_run };
                        schema::squash(&config, &options, &mut reporter)
                    }
                    SchemaCommand::Down { steps, dry_run, discard, force, .. } => {
                        let options = schema::DownOptions { steps, dry_run, discard, force };
                        schema::down(&config, &options, &mut reporter)
                    }
                    SchemaCommand::Show { paths, sql, .. } => {
                        schema::show(&config, &paths, sql, verbose, &mut reporter)
                    }
                },
                Command::Query(command) => match command {
                    QueryCommand::New { name, kind, file, .. } => {
                        use query::QueryKind;
                        let kind = match kind {
                            NewKind::One => QueryKind::One,
                            NewKind::Many => QueryKind::Many,
                            NewKind::Exec => QueryKind::Exec,
                            NewKind::Execrows => QueryKind::ExecRows,
                            NewKind::Listen => QueryKind::Listen,
                        };
                        query::new(&config, &name, kind, file, &mut reporter)
                    }
                    QueryCommand::Check { .. } => query::check(&config, verbose, &mut reporter),
                    QueryCommand::Go { out, package, check, .. } => {
                        query::go(&config, out, package, check, verbose, &mut reporter)
                    }
                    QueryCommand::Py { out, check, .. } => {
                        query::py(&config, out, check, verbose, &mut reporter)
                    }
                    QueryCommand::Ts { out, check, .. } => {
                        query::ts(&config, out, check, verbose, &mut reporter)
                    }
                },
                Command::Fmt { paths, check, width, keywords, .. } => {
                    let mut options = config.format.clone();
                    if let Some(width) = width {
                        options.width = width;
                    }
                    match keywords {
                        Some(KeywordCase::Lower) => options.keywords = pgc::format::Case::Lower,
                        Some(KeywordCase::Upper) => options.keywords = pgc::format::Case::Upper,
                        None => {}
                    }
                    tidy::fmt(&config, &paths, check, &options, &mut reporter)
                }
                Command::Check { .. } => check_all(&config, verbose, &mut reporter),
                Command::Lint { rules: true, .. } => Some(tidy::rules()),
                Command::Lint { explain: Some(rule), .. } => tidy::explain(&rule, &mut reporter),
                Command::Lint { paths, fix, ignore, .. } => {
                    tidy::lint(&config, &paths, fix, &ignore, &mut reporter)
                }
                Command::Parse { .. } | Command::Completions { .. } => unreachable!(),
            },
        },
    };
    // In JSON, the result is in the object.
    let output = if reporter.is_json() { reporter.finish_json() } else { output };
    if let Some(output) = output {
        // A closed pipe, as in `pgc fmt x.sql | head`, is not worth reporting.
        let _ = io::stdout().write_all(output.as_bytes());
    }
    if reporter.failed() { ExitCode::FAILURE } else { ExitCode::SUCCESS }
}

/// `pgc check`: each offline check, all of them whatever fails.
fn check_all(config: &Config, verbose: bool, reporter: &mut Reporter) -> Option<String> {
    let has_queries = std::fs::read_dir(&config.queries).is_ok_and(|mut entries| entries.next().is_some());
    let code = query::generated_go(config)
        || query::generated_py(config)
        || query::generated_ts(config)
        || skill::written(config);
    let steps: [(&str, bool); 5] = [
        ("schema", config.schema.exists()),
        ("queries", has_queries),
        ("code", code),
        ("lint", true),
        ("format", true),
    ];
    let mut results = serde_json::Map::new();
    let mut failed_steps = Vec::new();
    for (step, present) in steps {
        if !present {
            results.insert(step.into(), serde_json::Value::Null);
            continue;
        }
        let before = reporter.take_failed();
        match step {
            "schema" => {
                // On failure, the SQL that no migration makes.
                if let Some(sql) = schema::check(config, verbose, reporter)
                    && !sql.is_empty()
                    && !reporter.is_json()
                {
                    reporter.info(sql.trim_end());
                }
            }
            "queries" => {
                query::check(config, verbose, reporter);
            }
            "code" => {
                // A query with errors is reported once, by the step before.
                if results.get("queries") == Some(&false.into()) {
                    results.insert(step.into(), serde_json::Value::Null);
                    reporter.restore_failed(before);
                    continue;
                }
                // Each language on its own, so that one failing does not hide the other.
                let mut failed = false;
                if query::generated_go(config) {
                    query::go(config, None, None, true, verbose, reporter);
                    failed |= reporter.take_failed();
                }
                if query::generated_py(config) {
                    query::py(config, None, true, verbose, reporter);
                    failed |= reporter.take_failed();
                }
                if query::generated_ts(config) {
                    query::ts(config, None, true, verbose, reporter);
                    failed |= reporter.take_failed();
                }
                if skill::written(config) {
                    skill::skill(config, false, None, true, reporter);
                }
                reporter.restore_failed(failed);
            }
            "lint" => {
                tidy::lint(config, &[], false, &[], reporter);
            }
            _ => {
                tidy::fmt(config, &[], true, &config.format, reporter);
            }
        }
        let failed = reporter.take_failed();
        reporter.restore_failed(before || failed);
        results.insert(step.into(), (!failed).into());
        if failed {
            failed_steps.push(step);
        }
    }
    reporter.set("checks", results);
    let ran: Vec<&str> = steps.iter().filter(|(_, present)| *present).map(|(step, _)| *step).collect();
    if failed_steps.is_empty() {
        reporter.info(&format!("ok: {}", ran.join(", ")));
    } else {
        reporter.error(&format!("failed: {}", failed_steps.join(", ")));
    }
    Some(String::new())
}

/// The settings given as flags, which only the commands that use them take.
fn settings(command: &Command, o: &mut Overrides) {
    match command {
        Command::Init { schema_setting, migrations_setting, queries_setting } => {
            schema_setting.set(o);
            migrations_setting.set(o);
            queries_setting.set(o);
        }
        Command::Fmt { schema_setting, queries_setting, .. }
        | Command::Lint { schema_setting, queries_setting, .. }
        | Command::Query(
            QueryCommand::Check { schema_setting, queries_setting, .. }
            | QueryCommand::Go { schema_setting, queries_setting, .. }
            | QueryCommand::Py { schema_setting, queries_setting, .. }
            | QueryCommand::Ts { schema_setting, queries_setting, .. },
        ) => {
            schema_setting.set(o);
            queries_setting.set(o);
        }
        Command::Query(QueryCommand::New { queries_setting, .. }) => queries_setting.set(o),
        Command::Check { schema_setting, migrations_setting, queries_setting, .. } => {
            schema_setting.set(o);
            migrations_setting.set(o);
            queries_setting.set(o);
        }
        Command::Schema(command) => match command {
            SchemaCommand::Diff { schema_setting, migrations_setting, .. }
            | SchemaCommand::Gen { schema_setting, migrations_setting, .. }
            | SchemaCommand::New { schema_setting, migrations_setting, .. }
            | SchemaCommand::Check { schema_setting, migrations_setting, .. } => {
                schema_setting.set(o);
                migrations_setting.set(o);
            }
            SchemaCommand::Apply { schema_setting, migrations_setting, db_setting, .. }
            | SchemaCommand::Status { schema_setting, migrations_setting, db_setting, .. } => {
                schema_setting.set(o);
                migrations_setting.set(o);
                db_setting.set(o);
            }
            SchemaCommand::Drift { migrations_setting, db_setting, .. }
            | SchemaCommand::Squash { migrations_setting, db_setting, .. }
            | SchemaCommand::Down { migrations_setting, db_setting, .. } => {
                migrations_setting.set(o);
                db_setting.set(o);
            }
            SchemaCommand::Dev { schema_setting, db_setting, .. } => {
                schema_setting.set(o);
                db_setting.set(o);
            }
            SchemaCommand::Show { schema_setting, .. } => schema_setting.set(o),
        },
        Command::Parse { .. } | Command::Completions { .. } | Command::Skill { .. } => {}
    }
}

/// Parses each file and joins the output of `print` for each. Stops at the
/// first file that cannot be read or parsed.
fn each_file(
    files: &[PathBuf],
    reporter: &mut Reporter,
    print: impl Fn(&[pgc::ast::Statement]) -> String,
) -> Option<String> {
    let sources = input::read_files(files).map_err(|error| reporter.io_error(&error)).ok()?;
    let mut output = String::new();
    for source in &sources {
        let statements =
            pgc::parse(&source.text).map_err(|error| reporter.parse_error(source, &error)).ok()?;
        output.push_str(&print(&statements));
    }
    Some(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `pgc ...` the skill names is a command pgc has, with flags it
    /// takes: the skill must not send an agent to something that is not there.
    #[test]
    fn the_skill_names_only_what_exists() {
        let text = skill::text();
        let mentions: Vec<&str> = text
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|s| s.starts_with("pgc ") && !s.starts_with("pgc = "))
            .collect();
        assert!(mentions.len() > 20, "{mentions:?}");
        let root = Cli::command();
        for mention in mentions {
            let mut command = &root;
            let mut flags_of = vec![&root];
            for word in mention.split_whitespace().skip(1) {
                if let Some(flag) = word.strip_prefix("--") {
                    let known = flag == "help"
                        || flags_of.iter().any(|c| c.get_arguments().any(|a| a.get_long() == Some(flag)));
                    assert!(known, "`{mention}`: {} has no --{flag}", command.get_name());
                } else if word.chars().all(|c| c.is_ascii_uppercase() || c == '_') {
                    // A placeholder, such as NAME or COMMAND.
                } else if let Some(sub) = command.find_subcommand(word) {
                    command = sub;
                    flags_of.push(sub);
                } else {
                    // An argument, such as a migration name: only after the command.
                    assert!(
                        !command.has_subcommands(),
                        "`{mention}`: {} has no command {word}",
                        command.get_name()
                    );
                }
            }
        }
    }
}
