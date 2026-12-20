// Runs the generated TypeScript on PostgreSQL, and checks what comes back.
// tests/codegen.rs runs it, with PGHOST and PGDATABASE set.

import assert from "node:assert/strict";
import pg from "pg";
import { countPeople } from "./db/admin/stats.js";
import * as events from "./db/events.js";
import * as people from "./db/people.js";
import type { Listener } from "./db/pgc.js";

const pool = new pg.Pool();
const client = await pool.connect();
const id = await people.createPerson(pool, {
  name: "Ada",
  mood: "it's ok",
  moods: ["happy", "sad"],
  born: "1815-12-10",
  score: "12345678.91",
  data: [1, { a: "b" }],
  photo: new Uint8Array([0, 1, 255]),
  attrs: { k: 'v "q"', n: null },
  bigIds: [9007199254740993n, 2],
  localSeen: "2026-12-18 10:00:00",
  span: "1 day 02:00:00",
  uid: "5b9c2a54-0f00-4e5a-9a43-6f1e5f9d2a10",
});
// A PoolClient runs queries too, as in a transaction.
const other = await people.createPerson(client, {
  name: "Bob",
  mood: null,
  moods: [],
  born: null,
  score: null,
  data: null,
  photo: null,
  attrs: null,
  bigIds: [],
  localSeen: null,
  span: null,
  uid: null,
});
client.release();

const p = await people.getPerson(pool, { id });
assert.ok(p !== null);
assert.equal(p.id, id);
assert.equal(typeof p.id, "bigint");
assert.equal(p.mood, "it's ok");
assert.deepEqual(p.moods, ["happy", "sad"]);
assert.equal(p.born, "1815-12-10");
assert.ok(p.seen instanceof Date && Math.abs(p.seen.getTime() - Date.now()) < 60_000);
assert.equal(p.localSeen, "2026-12-18 10:00:00");
assert.equal(p.score, "12345678.91");
assert.equal(p.ratio, 1.5);
assert.equal(p.tiny, 1);
assert.equal(p.active, true);
assert.deepEqual(p.tags, []);
assert.deepEqual(p.bigIds, [9007199254740993n, 2n]);
assert.deepEqual(p.data, [1, { a: "b" }]);
assert.deepEqual(p.photo, new Uint8Array([0, 1, 255]));
assert.equal(p.uid, "5b9c2a54-0f00-4e5a-9a43-6f1e5f9d2a10");
assert.deepEqual(p.attrs, { k: 'v "q"', n: null });
assert.equal(p.span, "1 day 02:00:00");

assert.deepEqual(await people.listPeople(pool, { mood: "it's ok" }), [
  { id, name: "Ada", moods: ["happy", "sad"], tags: [] },
]);
assert.deepEqual(await people.personMood(pool, { id: other }), { mood: null });
assert.equal(await people.personMood(pool, { id: 0 }), null);
assert.deepEqual(await people.names(pool), ["Ada", "Bob"]);
assert.equal(await countPeople(pool), 2n);
await people.touch(pool, { id });
assert.equal(await people.delete_(pool, { id: other }), 1);
assert.equal(await people.delete_(pool, { id: other }), 0);

// A listener on a client of its own hears what a query on the pool notifies.
const listener = new pg.Client();
await listener.connect();
const added: string[] = [];
const pings: string[] = [];
const stopAdded = await events.personAdded(listener, (name) => added.push(name));
const stopPings = await events.pings(listener, (payload) => pings.push(payload));
await events.announcePerson(pool, { name: "Ada" });
await events.ping(pool);
await until(() => added.length === 1 && pings.length === 1);
assert.deepEqual(added, ["Ada"]);
assert.deepEqual(pings, [""]);
await stopAdded();
await events.announcePerson(pool, { name: "Bob" });
await events.ping(pool);
await until(() => pings.length === 2);
assert.deepEqual(added, ["Ada"]);
await stopPings();
await listener.end();
const listens = (_: Listener) => {};
// @ts-expect-error A Pool's connections are shared: it does not listen.
listens(pool);

await pool.end();
console.log("ok");

/** Waits until `done`, for a second at most. */
async function until(done: () => boolean): Promise<void> {
  for (let i = 0; i < 100 && !done(); i++) {
    await new Promise((resolve) => setTimeout(resolve, 10));
  }
}
