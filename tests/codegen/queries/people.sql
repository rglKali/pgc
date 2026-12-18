-- name: GetPerson :one
-- GetPerson finds a person by id.
select * from people where id = @id;

-- name: ListPeople :many
-- ListPeople lists people
-- in a mood.
select id, name, moods, tags from people where mood = @mood order by id;

-- name: CreatePerson :one
insert into people (name, mood, moods, born, score, data, photo, attrs, big_ids, local_seen, span, uid)
values (@name, @mood, @moods, @born, @score, @data, @photo, @attrs, @big_ids, @local_seen, @span, @uid)
returning id;

-- name: PersonMood :one
select mood from people where id = @id;

-- name: Delete :execrows
delete from people where id = @id;

-- name: Touch :exec
update people set seen = now() where id = @id;

-- name: Names :many
select name from people order by id;
