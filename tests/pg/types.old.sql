CREATE TYPE e AS ENUM ('b', 'd'); CREATE TYPE c AS (x int, y int);
CREATE DOMAIN pos AS int CHECK (VALUE > 0);
CREATE TYPE gone AS ENUM ('z');
CREATE TABLE uses (p pos, e e);
