CREATE TYPE e AS ENUM ('a', 'b', 'c', 'd', 'e'); CREATE TYPE c AS (x bigint, z text);
CREATE DOMAIN pos AS int NOT NULL DEFAULT 1 CONSTRAINT pos_check CHECK (VALUE >= 1);
CREATE TABLE uses (p pos, e e, c c);
CREATE TABLE t (e e, c c, p pos);
COMMENT ON TYPE e IS 'letters';
