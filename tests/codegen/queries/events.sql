-- name: PersonAdded :listen
-- PersonAdded hears of each person added.
listen person_added;

-- name: AnnouncePerson :exec
select pg_notify('person_added', @name);

-- name: Ping :exec
notify "Ping";

-- name: Pings :listen
listen "Ping";
