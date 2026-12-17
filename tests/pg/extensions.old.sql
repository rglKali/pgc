create extension citext;
create table users (
    id bigint generated always as identity primary key,
    email citext not null unique
);
