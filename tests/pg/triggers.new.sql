create table accounts (
    id bigint generated always as identity primary key,
    name text not null,
    balance numeric not null default 0,
    updated_at timestamptz not null default now()
);
create table audit (
    id bigint generated always as identity primary key,
    table_name text not null,
    changed int not null,
    at timestamptz not null default now()
);
create table events (id bigint not null, at date not null) partition by range (at);
create table events_2026 partition of events for values from ('2026-01-01') to ('2027-01-01');
create view account_names as select id, name from accounts;

-- The body changes.
create function touch() returns trigger language plpgsql as $$
begin
    new.updated_at := clock_timestamp();
    return new;
end
$$;

-- Trigger arguments come through tg_argv.
create function audit_rows() returns trigger language plpgsql as $$
begin
    insert into audit (table_name, changed) select tg_argv[0], count(*) from new_rows;
    return null;
end
$$;

create function check_balance() returns trigger language plpgsql as $$
begin
    if new.balance < 0 then
        raise exception 'balance of % would be negative', new.id;
    end if;
    return null;
end
$$;

create function rename_account() returns trigger language plpgsql as $$
begin
    update accounts set name = new.name where id = old.id;
    return new;
end
$$;

create trigger accounts_touch before update of name, balance on accounts
    for each row when (old.* is distinct from new.*) execute function touch();
create trigger accounts_audit after update on accounts
    referencing new table as new_rows for each statement execute function audit_rows('accounts');
create constraint trigger accounts_balance after insert or update on accounts
    deferrable initially deferred for each row execute function check_balance();
create trigger account_names_update instead of update on account_names
    for each row execute function rename_account();
alter table accounts disable trigger accounts_audit;

-- Functions made after the table that their trigger and policy use: the
-- table goes first when they are all dropped, but after the function that
-- takes its row.
create table jobs (id bigint primary key, owner text not null);
create function describe_job(j jobs) returns text language sql as $$ select j.id::text $$;
create function notify_job() returns trigger language plpgsql as $$
begin
    perform pg_notify('jobs', new.id::text);
    return new;
end
$$;
create trigger jobs_notify after insert on jobs for each row execute function notify_job();
create function is_owner(owner text) returns boolean language sql stable as $$ select $1 = current_user $$;
alter table jobs enable row level security;
create policy jobs_owner on jobs using (is_owner(owner));
