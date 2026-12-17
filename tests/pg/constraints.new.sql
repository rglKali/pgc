CREATE TABLE p (id int PRIMARY KEY, code text);
CREATE TABLE t (id int PRIMARY KEY, p int REFERENCES p ON DELETE CASCADE, x int CHECK (x > 1), y int, UNIQUE (x, y) DEFERRABLE);
CREATE INDEX t_y ON t (y DESC); CREATE INDEX t_z ON t (x, y) WHERE y > 0;
COMMENT ON CONSTRAINT t_x_check ON t IS 'positive';
CREATE TABLE ex (r int4range);
ALTER TABLE t ADD CONSTRAINT t_y_check CHECK (y < 100) NOT VALID;
