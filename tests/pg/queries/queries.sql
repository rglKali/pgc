-- Queries prepared on PostgreSQL by tests/pg.rs, which compares the types it
-- gives parameters and columns with pgc's. Above a query, `-- postgres
-- refuses` says PostgreSQL cannot prepare it: pgc must refuse it too.

-- A parameter takes its type from its first use, in the order PostgreSQL
-- reads the query: compared with only an untyped literal, it is text.

-- name: SetStatus :exec
-- postgres refuses
update tasks set status = @status, done_at = case when @status = 'done' then now() end where id = @id;

-- name: SetStatusCast :exec
update tasks set status = @status, done_at = case when @status::status = 'done' then now() end where id = @id;

-- name: SetStatusWhere :exec
-- postgres refuses
update tasks set status = @status where @status = 'done';

-- name: SetStatusTypedInWhere :exec
update tasks set done_at = case when @status = 'done' then now() end where status = @status;

-- name: InsertStatus :exec
-- postgres refuses
insert into tasks (status, title, done_at) values (@status, @title, case when @status = 'done' then now() end);

-- name: InsertStatusUpsert :exec
insert into tasks (id, status, title) overriding system value values (@id, @status, @title)
on conflict (id) do update set done_at = case when @status = 'done' then now() end;

-- name: WhereTypedFirst :many
select id from tasks where status = @status and @status = 'done';

-- name: WhereTextFirst :many
-- postgres refuses
select id from tasks where @status = 'done' and status = @status;

-- name: WhereTextFirstOr :many
-- postgres refuses
select id from tasks where @status = 'done' or status = @status;

-- name: WhereCastText :many
-- postgres refuses
select id from tasks where status::text = @status and status = @status;

-- name: SelectBeforeWhere :many
select status = @status as same from tasks where @status = 'done';

-- name: SelectTextFirst :many
-- postgres refuses
select @status = 'done' as done from tasks where status = @status;

-- name: OrderByAfterWhere :many
select id from tasks where status = @status order by @status = 'done';

-- name: OrderByTextFirst :many
-- postgres refuses
select id from tasks where @status = 'done' order by status = @status;

-- name: TwoUnknowns :many
-- postgres refuses
select id from tasks where @a = @b and status = @a;

-- Text that other string types take.

-- name: CodeAsText :many
select id from tasks where @code = 'x' and code = @code;

-- name: TitleAsText :many
select id from tasks where @title = 'x' and title = @title;

-- Types that pgc must give as PostgreSQL does.

-- name: Points :many
select id, points + @n as more, points * 2 as twice from tasks where points > @min;

-- name: Tags :many
select id, tags from tasks where @tag = any (tags);

-- name: CountDone :one
select count(*) as n from tasks where status = 'done';

-- name: Insert :one
insert into tasks (title, code, points) values (@title, @code, @points) returning id, status, done_at;

-- name: Rename :execrows
update tasks set title = @title, code = @code where id = @id;

-- name: Sequence :one
select nextval(pg_get_serial_sequence('tasks', 'id')) as id;

-- name: Marked :one
with c as (select count(*) as "k!" from tasks) select k as "total!" from c;

-- name: NotifyTask :exec
select pg_notify('tasks', @payload);

-- name: NotifyTaskId :exec
select pg_notify('tasks', @id::text);

-- name: NotifyDone :exec
notify tasks, 'done';

-- name: ListenTasks :listen
listen tasks;

-- name: NotifyPayloadParam :exec
-- postgres refuses
notify tasks, @payload;
