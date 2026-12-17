"""Normalizes `pg_dump --schema-only` output so two dumps of the same schema compare equal.

Sorts the dump's objects, and the lines of CREATE TABLE bodies, because the
column order of a migrated table can differ: PostgreSQL adds new columns at
the end. Sorts the GRANT and REVOKE lines of each object too: pg_dump writes
them in the order they were granted.
"""

import re
import sys

text = "".join(
    line for line in sys.stdin if not line.startswith(("\\restrict", "\\unrestrict"))
)
blocks = re.split(r"\n--\n-- (?=Name: )", text)


def sort_body(match):
    lines = [line.rstrip(",") for line in match.group(2).split("\n") if line.strip()]
    return match.group(1) + "\n".join(sorted(lines)) + "\n" + match.group(3)


def sort_acl(block):
    if "; Type: ACL;" not in block.split("\n", 1)[0]:
        return block
    head, _, body = block.partition("\n--\n")
    return (
        head
        + "\n--\n"
        + "\n".join(sorted(line for line in body.split("\n") if line.strip()))
    )


out = [
    sort_acl(
        re.sub(
            r"(CREATE (?:UNLOGGED )?TABLE [^\n]*\(\n)(.*?)\n(\)[^\n]*;)",
            sort_body,
            block,
            flags=re.DOTALL,
        ).strip()
    )
    for block in blocks[1:]
]
print("\n\n".join(sorted(out)))
