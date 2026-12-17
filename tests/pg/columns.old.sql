CREATE TABLE t (id int PRIMARY KEY, a text, b int NOT NULL DEFAULT 1, c int, old_name text, e int GENERATED ALWAYS AS (b * 2) STORED, s serial);
