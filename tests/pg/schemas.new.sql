CREATE TYPE app_s_type AS (q int);
CREATE SCHEMA app; CREATE TABLE app.t (a int, b app_s_type);
CREATE EXTENSION IF NOT EXISTS citext;
CREATE TABLE keep (a int, e citext);
COMMENT ON SCHEMA app IS 'the app';
