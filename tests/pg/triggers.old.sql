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

create function touch() returns trigger language plpgsql as $$
begin
    new.updated_at := now();
    return new;
end
$$;

create function audit_rows() returns trigger language plpgsql as $$
begin
    insert into audit (table_name, changed) select tg_table_name, count(*) from new_rows;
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

create function stamp_event() returns trigger language plpgsql as $$
begin
    return new;
end
$$;

create trigger accounts_touch before update on accounts
    for each row when (old.* is distinct from new.*) execute function touch();
create trigger accounts_audit after insert on accounts
    referencing new table as new_rows for each statement execute function audit_rows();
create constraint trigger accounts_balance after insert or update on accounts
    deferrable initially deferred for each row execute function check_balance();
create trigger events_stamp before insert on events for each row execute function stamp_event();
