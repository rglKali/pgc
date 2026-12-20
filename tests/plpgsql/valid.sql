create type mood as enum ('happy', 'sad');
create table accounts (
    id bigint generated always as identity primary key,
    name text not null,
    balance numeric not null default 0,
    mood mood,
    tags text[] not null default '{}',
    updated_at timestamptz not null default now()
);
create table audit (id bigint generated always as identity primary key, what text not null, n int);
create table directives_t (name text);

create function everything(p_id bigint, inout total numeric, out label text, variadic extra text[])
language plpgsql as $body$
<<main>>
declare
    a accounts%rowtype;
    b accounts;
    bal accounts.balance%type;
    copy_of bal%type;
    r record;
    i int := 0;
    k constant int not null default 10;
    s text collate "C" = 'x';
    arr int[] := array[1, 2, 3];
    elem int;
    cur cursor for select id from accounts;
    c2 no scroll cursor (lim int) is select id from accounts limit lim;
    first_arg alias for $1;
    rows_done bigint;
begin
    select * into strict a from accounts where id = p_id;
    select balance, name into bal, label from accounts where id = first_arg;
    b := a;
    copy_of := bal + 1;
    total := coalesce(total, 0) + bal + copy_of;
    if a.balance < 0 then
        raise exception 'negative balance on % (%)', a.id, a.name using hint = 'top up', errcode = 'P0001';
    elsif a.balance = 0 then
        raise notice 'zero %%';
    elseif a.mood = 'sad' then
        perform pg_sleep(0);
    else
        null;
    end if;
    case a.mood
        when 'happy', 'sad' then i := i + 1;
        else i := 0;
    end case;
    case
        when i > k then i := k;
        else null;
    end case;
    for j in 1..k by 2 loop
        i := i + j;
        continue when j = 3;
        exit when i > 100;
    end loop;
    for j in reverse 10..1 loop
        i := i - j;
    end loop;
    <<rows>>
    for r in select id, name from accounts order by id loop
        label := r.name;
        exit rows when r.id > 5;
    end loop rows;
    for r in execute 'select id from accounts where id > $1' using p_id loop
        i := i + 1;
    end loop;
    foreach elem in array arr loop
        i := i + elem;
    end loop;
    for r in cur loop
        i := i + 1;
    end loop;
    while i > 0 loop
        i := i - 1;
    end loop;
    loop
        exit;
    end loop;
    insert into audit (what, n) values (label, i) returning id into rows_done;
    update accounts set balance = balance + 1 where id = p_id;
    get diagnostics rows_done = row_count;
    if not found then
        raise 'nothing updated';
    end if;
    delete from audit where audit.n = main.i;
    execute format('select count(*) from %I', 'accounts') into i;
    assert i >= 0, 'never negative';
    begin
        insert into audit (what) values ('x');
    exception
        when unique_violation or sqlstate '23503' then
            raise warning 'failed: % %', sqlstate, sqlerrm;
        when others then
            raise;
    end;
    with recent as (select id from accounts where updated_at > now() - interval '1 day')
    select count(*) into i from recent;
    total := total + array_length(extra, 1);
end
$body$;

create function stamp() returns trigger language plpgsql as $$
begin
    if tg_op = 'UPDATE' and new.balance is distinct from old.balance then
        new.updated_at := now();
    end if;
    insert into audit (what, n) values (tg_table_name || ':' || tg_argv[0], tg_nargs);
    return new;
end
$$;
create trigger accounts_stamp before update on accounts for each row execute function stamp('a');

create function counts() returns table (what text, n bigint) language plpgsql as $$
begin
    return query select audit.what, count(*) from audit group by audit.what;
    what := 'total';
    n := 0;
    return next;
end
$$;

create function sq(x int) returns int language plpgsql immutable as 'begin return x * x; end';
create function quoted() returns text language plpgsql as 'begin return ''it''''s''; end';

-- Directives at the top of a body.
create function directives_use_column(name text) returns text language plpgsql as $$
#variable_conflict use_column
#print_strict_params on
declare
    found text;
begin
    select name into found from directives_t where name = directives_use_column.name;
    return found;
end $$;

create function directives_use_variable(name text) returns bigint language plpgsql as $$
-- a comment first
#variable_conflict use_variable
begin
    return (select count(*) from directives_t where directives_t.name = name);
end $$;

-- Notifications.
create function notifies() returns trigger language plpgsql as $$
begin
    notify accounts_changed;
    notify "Accounts", 'changed';
    perform pg_notify('accounts', new.id::text);
    listen elsewhere;
    unlisten *;
    return new;
end $$;
