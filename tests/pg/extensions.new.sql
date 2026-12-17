create extension citext;
create extension ltree;
create extension hstore;
create extension pg_trgm;
create extension pgcrypto;
create extension "uuid-ossp";
create table users (
    id bigint generated always as identity primary key,
    email citext not null unique,
    token uuid not null default uuid_generate_v4(),
    salt bytea default gen_random_bytes(16),
    path ltree,
    attrs hstore,
    name text
);
create index users_path_idx on users using gist (path);
create index users_name_trgm on users using gin (name gin_trgm_ops);
create index users_attrs_idx on users using gin (attrs);
