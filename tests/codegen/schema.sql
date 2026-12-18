create extension if not exists hstore;
create type mood as enum ('happy', 'sad', 'it''s ok');
create table people (
    id bigint generated always as identity primary key,
    name text not null,
    mood mood,
    moods mood[] not null default '{}',
    born date,
    seen timestamptz not null default now(),
    local_seen timestamp,
    score numeric(10, 2),
    ratio float8 not null default 1.5,
    tiny int2 not null default 1,
    active boolean not null default true,
    tags text[] not null default '{}',
    big_ids bigint[] not null default '{}',
    data jsonb,
    photo bytea,
    uid uuid,
    attrs hstore,
    span interval
);
