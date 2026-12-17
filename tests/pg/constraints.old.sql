CREATE TABLE p (id int PRIMARY KEY, code text UNIQUE);
CREATE TABLE t (id int PRIMARY KEY, p int REFERENCES p, x int CHECK (x > 0), y int);
CREATE INDEX t_y ON t (y); CREATE INDEX t_x ON t (x);
CREATE TABLE ex (r int4range, EXCLUDE USING gist (r WITH &&));
