-- The schema of queries.sql, which tests/pg.rs prepares on PostgreSQL.
create type status as enum ('open', 'done');

create table tasks (
    id bigint generated always as identity primary key,
    status status not null default 'open',
    title text not null,
    code varchar(16),
    points int4 not null default 0,
    done_at timestamptz,
    tags text[] not null default '{}'
);
