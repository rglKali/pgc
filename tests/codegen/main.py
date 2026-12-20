# Type-checked with the generated Python, not run: tests/codegen.rs checks it
# with ty, which must accept what works and refuse what does not.

import asyncpg

from db import events


async def main(conn: asyncpg.Connection, pool: asyncpg.Pool) -> None:
    async def heard(payload: str) -> None:
        print(payload)

    stop = await events.person_added(conn, heard)
    await stop()
    async with pool.acquire() as pooled:
        await events.person_added(pooled, heard)
    # A pool's connections are shared: it does not listen.
    await events.person_added(pool, heard)  # ty: ignore[invalid-argument-type]
