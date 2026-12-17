-- The schema the PostgreSQL 18 regression tests leave behind, as pg_dump --schema-only
-- writes it, less what pgc does not model. From the PostgreSQL sources (PostgreSQL License).
--
-- PostgreSQL database dump
--


-- Dumped from database version 18.7 (Homebrew)
-- Dumped by pg_dump version 18.7 (Homebrew)

SET statement_timeout = 0;
SET lock_timeout = 0;
SET idle_in_transaction_session_timeout = 0;
SET transaction_timeout = 0;
SET client_encoding = 'UTF8';
SET standard_conforming_strings = on;
SELECT pg_catalog.set_config('search_path', '', false);
SET check_function_bodies = false;
SET xmloption = content;
SET client_min_messages = warning;
SET row_security = off;

--
-- Name: fkpart3; Type: SCHEMA; Schema: -; Owner: -
--

CREATE SCHEMA fkpart3;


--
-- Name: fkpart4; Type: SCHEMA; Schema: -; Owner: -
--

CREATE SCHEMA fkpart4;


--
-- Name: fkpart5; Type: SCHEMA; Schema: -; Owner: -
--

CREATE SCHEMA fkpart5;


--
-- Name: fkpart6; Type: SCHEMA; Schema: -; Owner: -
--

CREATE SCHEMA fkpart6;


--
-- Name: generated_stored_tests; Type: SCHEMA; Schema: -; Owner: -
--

CREATE SCHEMA generated_stored_tests;


--
-- Name: generated_virtual_tests; Type: SCHEMA; Schema: -; Owner: -
--

CREATE SCHEMA generated_virtual_tests;


--
-- Name: mvtest_mvschema; Type: SCHEMA; Schema: -; Owner: -
--

CREATE SCHEMA mvtest_mvschema;


--
-- Name: regress_indexing; Type: SCHEMA; Schema: -; Owner: -
--

CREATE SCHEMA regress_indexing;


--
-- Name: regress_rls_schema; Type: SCHEMA; Schema: -; Owner: -
--

CREATE SCHEMA regress_rls_schema;


--
-- Name: gtestdomain1; Type: DOMAIN; Schema: generated_stored_tests; Owner: -
--

CREATE DOMAIN generated_stored_tests.gtestdomain1 AS integer
	CONSTRAINT gtestdomain1_check CHECK ((VALUE < 10));


--
-- Name: gtestdomain1range; Type: TYPE; Schema: generated_stored_tests; Owner: -
--

CREATE TYPE generated_stored_tests.gtestdomain1range AS RANGE (
    subtype = generated_stored_tests.gtestdomain1,
    multirange_type_name = generated_stored_tests.gtestdomain1multirange
);


--
-- Name: gtestdomainnn; Type: DOMAIN; Schema: generated_stored_tests; Owner: -
--

CREATE DOMAIN generated_stored_tests.gtestdomainnn AS integer
	CONSTRAINT gtestdomainnn_check CHECK ((VALUE IS NOT NULL));


--
-- Name: gtestdomain1; Type: DOMAIN; Schema: generated_virtual_tests; Owner: -
--

CREATE DOMAIN generated_virtual_tests.gtestdomain1 AS integer
	CONSTRAINT gtestdomain1_check CHECK ((VALUE < 10));


--
-- Name: gtestdomain1range; Type: TYPE; Schema: generated_virtual_tests; Owner: -
--

CREATE TYPE generated_virtual_tests.gtestdomain1range AS RANGE (
    subtype = generated_virtual_tests.gtestdomain1,
    multirange_type_name = generated_virtual_tests.gtestdomain1multirange
);


--
-- Name: gtestdomainnn; Type: DOMAIN; Schema: generated_virtual_tests; Owner: -
--

CREATE DOMAIN generated_virtual_tests.gtestdomainnn AS integer
	CONSTRAINT gtestdomainnn_check CHECK ((VALUE IS NOT NULL));


--
-- Name: arrayrange; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.arrayrange AS RANGE (
    subtype = integer[],
    multirange_type_name = public.arraymultirange
);


--
-- Name: attview; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.attview AS
 SELECT 'b'::text AS a,
    3 AS b;


--
-- Name: attview_wrap; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.attview_wrap AS (
	v public.attview,
	x integer
);


--
-- Name: con; Type: DOMAIN; Schema: public; Owner: -
--

CREATE DOMAIN public.con AS integer
	CONSTRAINT con_check CHECK ((VALUE > 0));


--
-- Name: constraint_comments_dom; Type: DOMAIN; Schema: public; Owner: -
--

CREATE DOMAIN public.constraint_comments_dom AS integer;


--
-- Name: dom; Type: DOMAIN; Schema: public; Owner: -
--

CREATE DOMAIN public.dom AS integer;


--
-- Name: float8range; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.float8range AS RANGE (
    subtype = double precision,
    multirange_type_name = public.float8multirange,
    subtype_diff = float8mi
);


--
-- Name: insenum; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.insenum AS ENUM (
    'L1',
    'i1',
    'i2',
    'i3',
    'i4',
    'i5',
    'i6',
    'i7',
    'i8',
    'i9',
    'i10',
    'i11',
    'i12',
    'i13',
    'i14',
    'i15',
    'i16',
    'i17',
    'i18',
    'i19',
    'i20',
    'i21',
    'i22',
    'i23',
    'i24',
    'i25',
    'i26',
    'i27',
    'i28',
    'i29',
    'i30',
    'L2'
);


--
-- Name: mynums; Type: DOMAIN; Schema: public; Owner: -
--

CREATE DOMAIN public.mynums AS numeric(4,2)[];


--
-- Name: mynums2; Type: DOMAIN; Schema: public; Owner: -
--

CREATE DOMAIN public.mynums2 AS public.mynums;


--
-- Name: orderedpair; Type: DOMAIN; Schema: public; Owner: -
--

CREATE DOMAIN public.orderedpair AS integer[]
	CONSTRAINT orderedpair_check CHECK (((VALUE)[1] < (VALUE)[2]));


--
-- Name: planets; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.planets AS ENUM (
    'mercury',
    'venus',
    'earth',
    'mars',
    'jupiter',
    'saturn',
    'uranus',
    'neptune',
    'pluto'
);


--
-- Name: pos_int; Type: DOMAIN; Schema: public; Owner: -
--

CREATE DOMAIN public.pos_int AS integer NOT NULL
	CONSTRAINT pos_int_check CHECK ((VALUE > 0));


--
-- Name: stoplight; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.stoplight AS ENUM (
    'red',
    'yellow',
    'green'
);


--
-- Name: str_domain; Type: DOMAIN; Schema: public; Owner: -
--

CREATE DOMAIN public.str_domain AS text NOT NULL;


--
-- Name: str_domain2; Type: DOMAIN; Schema: public; Owner: -
--

CREATE DOMAIN public.str_domain2 AS text DEFAULT 'foo'::text
	CONSTRAINT str_domain2_check CHECK ((VALUE <> 'foo'::text));


--
-- Name: test_type3; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.test_type3 AS (
	b integer
);


--
-- Name: textrange; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.textrange AS RANGE (
    subtype = text,
    multirange_type_name = public.textmultirange,
    collation = pg_catalog."C"
);


--
-- Name: things; Type: DOMAIN; Schema: public; Owner: -
--

CREATE DOMAIN public.things AS integer
	CONSTRAINT meow CHECK ((VALUE < 11));


--
-- Name: tt_t0; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.tt_t0 AS (
	x integer,
	y numeric(8,2)
);


--
-- Name: tt_t1; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.tt_t1 AS (
	x integer,
	y numeric(8,2)
);


--
-- Name: varbitrange; Type: TYPE; Schema: public; Owner: -
--

CREATE TYPE public.varbitrange AS RANGE (
    subtype = bit varying,
    multirange_type_name = public.varbitmultirange
);


--
-- Name: gtest_trigger_func(); Type: FUNCTION; Schema: generated_stored_tests; Owner: -
--

CREATE FUNCTION generated_stored_tests.gtest_trigger_func() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF tg_op IN ('DELETE', 'UPDATE') THEN
    RAISE INFO '%: %: old = %', TG_NAME, TG_WHEN, OLD;
  END IF;
  IF tg_op IN ('INSERT', 'UPDATE') THEN
    RAISE INFO '%: %: new = %', TG_NAME, TG_WHEN, NEW;
  END IF;
  IF tg_op = 'DELETE' THEN
    RETURN OLD;
  ELSE
    RETURN NEW;
  END IF;
END
$$;


--
-- Name: gtest_trigger_func3(); Type: FUNCTION; Schema: generated_stored_tests; Owner: -
--

CREATE FUNCTION generated_stored_tests.gtest_trigger_func3() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  RAISE NOTICE 'OK';
  RETURN NEW;
END
$$;


--
-- Name: gtest_trigger_func4(); Type: FUNCTION; Schema: generated_stored_tests; Owner: -
--

CREATE FUNCTION generated_stored_tests.gtest_trigger_func4() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  NEW.a = 10;
  NEW.b = 300;
  RETURN NEW;
END;
$$;


--
-- Name: gtest_trigger_func(); Type: FUNCTION; Schema: generated_virtual_tests; Owner: -
--

CREATE FUNCTION generated_virtual_tests.gtest_trigger_func() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  IF tg_op IN ('DELETE', 'UPDATE') THEN
    RAISE INFO '%: %: old = %', TG_NAME, TG_WHEN, OLD;
  END IF;
  IF tg_op IN ('INSERT', 'UPDATE') THEN
    RAISE INFO '%: %: new = %', TG_NAME, TG_WHEN, NEW;
  END IF;
  IF tg_op = 'DELETE' THEN
    RETURN OLD;
  ELSE
    RETURN NEW;
  END IF;
END
$$;


--
-- Name: gtest_trigger_func3(); Type: FUNCTION; Schema: generated_virtual_tests; Owner: -
--

CREATE FUNCTION generated_virtual_tests.gtest_trigger_func3() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  RAISE NOTICE 'OK';
  RETURN NEW;
END
$$;


--
-- Name: gtest_trigger_func4(); Type: FUNCTION; Schema: generated_virtual_tests; Owner: -
--

CREATE FUNCTION generated_virtual_tests.gtest_trigger_func4() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  NEW.a = 10;
  NEW.b = 300;
  RETURN NEW;
END;
$$;


--
-- Name: mvtest_drop_the_index(); Type: FUNCTION; Schema: mvtest_mvschema; Owner: -
--

CREATE FUNCTION mvtest_mvschema.mvtest_drop_the_index() RETURNS boolean
    LANGUAGE plpgsql
    AS $$
BEGIN
  EXECUTE 'DROP INDEX IF EXISTS mvtest_mvschema.mvtest_drop_idx';
  RETURN true;
END;
$$;


--
-- Name: boo(integer); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.boo(integer) RETURNS integer
    LANGUAGE plpgsql IMMUTABLE STRICT
    AS $_$ BEGIN RAISE NOTICE 'boo: %', $1; RETURN $1; END; $_$;


--
-- Name: city_delete(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.city_delete() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
begin
    DELETE FROM city_table WHERE city_id = OLD.city_id;
    if NOT FOUND then RETURN NULL; end if;
    RETURN OLD;
end;
$$;


--
-- Name: city_insert(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.city_insert() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
declare
    ctry_id int;
begin
    if NEW.country_name IS NOT NULL then
        SELECT country_id, continent INTO ctry_id, NEW.continent
            FROM country_table WHERE country_name = NEW.country_name;
        if NOT FOUND then
            raise exception 'No such country: "%"', NEW.country_name;
        end if;
    else
        NEW.continent := NULL;
    end if;

    if NEW.city_id IS NOT NULL then
        INSERT INTO city_table
            VALUES(NEW.city_id, NEW.city_name, NEW.population, ctry_id);
    else
        INSERT INTO city_table(city_name, population, country_id)
            VALUES(NEW.city_name, NEW.population, ctry_id)
            RETURNING city_id INTO NEW.city_id;
    end if;

    RETURN NEW;
end;
$$;


--
-- Name: city_update(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.city_update() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
declare
    ctry_id int;
begin
    if NEW.country_name IS DISTINCT FROM OLD.country_name then
        SELECT country_id, continent INTO ctry_id, NEW.continent
            FROM country_table WHERE country_name = NEW.country_name;
        if NOT FOUND then
            raise exception 'No such country: "%"', NEW.country_name;
        end if;

        UPDATE city_table SET city_name = NEW.city_name,
                              population = NEW.population,
                              country_id = ctry_id
            WHERE city_id = OLD.city_id;
    else
        UPDATE city_table SET city_name = NEW.city_name,
                              population = NEW.population
            WHERE city_id = OLD.city_id;
        NEW.continent := OLD.continent;
    end if;

    if NOT FOUND then RETURN NULL; end if;
    RETURN NEW;
end;
$$;


--
-- Name: doubledecrement(public.pos_int); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.doubledecrement(p1 public.pos_int) RETURNS public.pos_int
    LANGUAGE plpgsql
    AS $$
declare v pos_int := 1;
begin
    v := p1 - 1;
    return v - 1;
end$$;


--
-- Name: dummy_update_func(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.dummy_update_func() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
  RAISE NOTICE 'dummy_update_func(%) called: action = %, old = %, new = %',
    TG_ARGV[0], TG_OP, OLD, NEW;
  RETURN NEW;
END;
$$;


--
-- Name: f1_times_10(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.f1_times_10() RETURNS trigger
    LANGUAGE plpgsql
    AS $$ begin new.f1 := new.f1 * 10; return new; end $$;


--
-- Name: fipshash(bytea); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.fipshash(bytea) RETURNS text
    LANGUAGE sql IMMUTABLE STRICT LEAKPROOF PARALLEL SAFE
    RETURN substr(encode(sha256($1), 'hex'::text), 1, 32);


--
-- Name: fipshash(text); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.fipshash(text) RETURNS text
    LANGUAGE sql IMMUTABLE STRICT LEAKPROOF PARALLEL SAFE
    RETURN substr(encode(sha256(($1)::bytea), 'hex'::text), 1, 32);


--
-- Name: func_with_set_params(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.func_with_set_params() RETURNS integer
    LANGUAGE sql IMMUTABLE STRICT
    SET search_path TO 'pg_catalog'
    SET extra_float_digits TO '2'
    SET work_mem TO '4MB'
    SET "DateStyle" TO 'iso, mdy'
    SET local_preload_libraries TO 'Mixed/Case', 'c:/''a"/path', '', '0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789'
    AS $$select 1;$$;


--
-- Name: inoutparam_succeed(anyrange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.inoutparam_succeed(OUT i anyelement, INOUT r anyrange) RETURNS record
    LANGUAGE sql
    AS $_$ select upper($1), $1 $_$;


--
-- Name: mr_inoutparam_succeed(anymultirange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.mr_inoutparam_succeed(OUT i anyelement, INOUT r anymultirange) RETURNS record
    LANGUAGE sql
    AS $_$ select upper($1), $1 $_$;


--
-- Name: mr_outparam_succeed(anymultirange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.mr_outparam_succeed(i anymultirange, OUT r anymultirange, OUT t text) RETURNS record
    LANGUAGE sql
    AS $_$ select $1, 'foo'::text $_$;


--
-- Name: mr_outparam_succeed2(anymultirange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.mr_outparam_succeed2(i anymultirange, OUT r anyarray, OUT t text) RETURNS record
    LANGUAGE sql
    AS $_$ select ARRAY[upper($1)], 'foo'::text $_$;


--
-- Name: mr_outparam_succeed3(anymultirange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.mr_outparam_succeed3(i anymultirange, OUT r anyrange, OUT t text) RETURNS record
    LANGUAGE sql
    AS $_$ select range_merge($1), 'foo'::text $_$;


--
-- Name: mr_outparam_succeed4(anyrange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.mr_outparam_succeed4(i anyrange, OUT r anymultirange, OUT t text) RETURNS record
    LANGUAGE sql
    AS $_$ select multirange($1), 'foo'::text $_$;


--
-- Name: mr_polymorphic(anyrange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.mr_polymorphic(i anyrange) RETURNS anymultirange
    LANGUAGE plpgsql
    AS $_$ begin return multirange($1); end; $_$;


--
-- Name: mr_table_succeed(anyelement, anymultirange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.mr_table_succeed(i anyelement, r anymultirange) RETURNS TABLE(i anyelement, r anymultirange)
    LANGUAGE sql
    AS $_$ select $1, $2 $_$;


--
-- Name: multirangetypes_sql(anymultirange, anyarray); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.multirangetypes_sql(q anymultirange, b anyarray, OUT c anyelement) RETURNS anyelement
    LANGUAGE sql
    AS $_$ select upper($1) + $2[1] $_$;


--
-- Name: no_op_trig_fn(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.no_op_trig_fn() RETURNS trigger
    LANGUAGE plpgsql
    AS $$begin RETURN NULL; end$$;


--
-- Name: non_strict(text); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.non_strict(text) RETURNS text
    LANGUAGE sql STRICT
    AS $_$select coalesce($1, 'got passed a null');$_$;


--
-- Name: outparam2_succeed(anyrange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.outparam2_succeed(r anyrange, OUT lu anyarray, OUT ul anyarray) RETURNS record
    LANGUAGE sql
    AS $_$ select array[lower($1), upper($1)], array[upper($1), lower($1)] $_$;


--
-- Name: outparam_succeed(anyrange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.outparam_succeed(i anyrange, OUT r anyrange, OUT t text) RETURNS record
    LANGUAGE sql
    AS $_$ select $1, 'foo'::text $_$;


--
-- Name: outparam_succeed2(anyrange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.outparam_succeed2(i anyrange, OUT r anyarray, OUT t text) RETURNS record
    LANGUAGE sql
    AS $_$ select ARRAY[upper($1)], 'foo'::text $_$;


--
-- Name: part_hashint4_noop(integer, bigint); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.part_hashint4_noop(value integer, seed bigint) RETURNS bigint
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    AS $$
    select value + seed;
    $$;


--
-- Name: part_hashtext_length(text, bigint); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.part_hashtext_length(value text, seed bigint) RETURNS bigint
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    AS $$
    select length(coalesce(value, ''))::int8
    $$;


--
-- Name: parted_trigfunc2(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.parted_trigfunc2() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
begin
  new.a = new.a + 1;
  return new;
end;
$$;


--
-- Name: plusone(integer); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.plusone(a integer) RETURNS integer
    LANGUAGE sql
    AS $$ SELECT a+1; $$;


--
-- Name: ptest10(integer, integer); Type: PROCEDURE; Schema: public; Owner: -
--

CREATE PROCEDURE public.ptest10(OUT a integer, IN b integer, IN c integer)
    LANGUAGE sql
    AS $$ SELECT b - c $$;


--
-- Name: ptest10(integer, integer, integer); Type: PROCEDURE; Schema: public; Owner: -
--

CREATE PROCEDURE public.ptest10(IN a integer, IN b integer, IN c integer)
    LANGUAGE sql
    AS $$ SELECT a + b - c $$;


--
-- Name: ptest11(integer[]); Type: PROCEDURE; Schema: public; Owner: -
--

CREATE PROCEDURE public.ptest11(OUT a integer, VARIADIC b integer[])
    LANGUAGE sql
    AS $$ SELECT b[1] + b[2] $$;


--
-- Name: ptest3(text); Type: PROCEDURE; Schema: public; Owner: -
--

CREATE PROCEDURE public.ptest3(IN y text)
    LANGUAGE sql
    AS $_$
CALL ptest1(y);
CALL ptest1($1);
$_$;


--
-- Name: ptest5(integer, text, integer); Type: PROCEDURE; Schema: public; Owner: -
--

CREATE PROCEDURE public.ptest5(IN a integer, IN b text, IN c integer DEFAULT 100)
    LANGUAGE sql
    AS $$
INSERT INTO cp_test VALUES(a, b);
INSERT INTO cp_test VALUES(c, b);
$$;


--
-- Name: ptest6(integer, anyelement); Type: PROCEDURE; Schema: public; Owner: -
--

CREATE PROCEDURE public.ptest6(IN a integer, IN b anyelement)
    LANGUAGE sql
    AS $$
SELECT NULL::int;
$$;


--
-- Name: ptest6a(anyelement); Type: PROCEDURE; Schema: public; Owner: -
--

CREATE PROCEDURE public.ptest6a(INOUT a anyelement, OUT b anyelement)
    LANGUAGE sql
    AS $_$
SELECT $1, $1;
$_$;


--
-- Name: ptest6b(anyelement); Type: PROCEDURE; Schema: public; Owner: -
--

CREATE PROCEDURE public.ptest6b(IN a anyelement, OUT b anyelement, OUT c anyarray)
    LANGUAGE sql
    AS $_$
SELECT $1, array[$1];
$_$;


--
-- Name: ptest6c(anyelement, anyelement); Type: PROCEDURE; Schema: public; Owner: -
--

CREATE PROCEDURE public.ptest6c(INOUT a anyelement, INOUT b anyelement)
    LANGUAGE sql
    AS $_$
SELECT $1, 1;
$_$;


--
-- Name: ptest7(text, text); Type: PROCEDURE; Schema: public; Owner: -
--

CREATE PROCEDURE public.ptest7(IN a text, IN b text)
    LANGUAGE sql
    AS $$
SELECT a = b;
$$;


--
-- Name: ptest8(text); Type: PROCEDURE; Schema: public; Owner: -
--

CREATE PROCEDURE public.ptest8(IN x text)
    LANGUAGE sql
    BEGIN ATOMIC
END;


--
-- Name: ptest9(); Type: PROCEDURE; Schema: public; Owner: -
--

CREATE PROCEDURE public.ptest9(OUT a integer)
    LANGUAGE sql
    AS $$
INSERT INTO cp_test VALUES (1, 'a');
SELECT 1;
$$;


--
-- Name: range_add_bounds(anymultirange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.range_add_bounds(anymultirange) RETURNS anyelement
    LANGUAGE sql
    AS $_$select lower($1) + upper($1)$_$;


--
-- Name: range_add_bounds(anyrange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.range_add_bounds(anyrange) RETURNS anyelement
    LANGUAGE sql
    AS $_$select lower($1) + upper($1)$_$;


--
-- Name: rangetypes_sql(anyrange, anyarray); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.rangetypes_sql(q anyrange, b anyarray, OUT c anyelement) RETURNS anyelement
    LANGUAGE sql
    AS $_$ select upper($1) + $2[1] $_$;


--
-- Name: rtest_viewfunc1(integer); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.rtest_viewfunc1(integer) RETURNS integer
    LANGUAGE sql
    AS $_$select count(*)::int4 from rtest_view2 where a = $1$_$;


--
-- Name: serializable_update_trig(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.serializable_update_trig() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
declare
	rec record;
begin
	new.description = 'updated in trigger';
	return new;
end;
$$;


--
-- Name: sro_ifun(integer); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.sro_ifun(integer) RETURNS integer
    LANGUAGE plpgsql IMMUTABLE
    AS $_$
BEGIN
	-- Below we set the table's owner to regress_sro_user
	ASSERT current_user = 'regress_sro_user',
		format('sro_ifun(%s) called by %s', $1, current_user);
	RETURN $1;
END;
$_$;


--
-- Name: table_succeed(anyrange); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.table_succeed(r anyrange) RETURNS TABLE(l anyelement, u anyelement)
    LANGUAGE sql
    AS $_$ select lower($1), upper($1) $_$;


--
-- Name: test_strict(text); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.test_strict(text) RETURNS text
    LANGUAGE sql
    AS $_$select coalesce($1, 'got passed a null');$_$;


--
-- Name: trig_nothing(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.trig_nothing() RETURNS trigger
    LANGUAGE plpgsql
    AS $$ begin return null; end $$;


--
-- Name: trigger_func(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.trigger_func() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
BEGIN
	RAISE NOTICE 'trigger_func(%) called: action = %, when = %, level = %', TG_ARGV[0], TG_OP, TG_WHEN, TG_LEVEL;
	RETURN NULL;
END;$$;


--
-- Name: trigger_notice(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.trigger_notice() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
  declare
    arg1 text = TG_ARGV[0];
    arg2 integer = TG_ARGV[1];
  begin
    raise notice 'trigger % on % % % for % args % %',
		TG_NAME, TG_TABLE_NAME, TG_WHEN, TG_OP, TG_LEVEL, arg1, arg2;
    return null;
  end;
  $$;


--
-- Name: trigger_parted_trigfunc(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.trigger_parted_trigfunc() RETURNS trigger
    LANGUAGE plpgsql
    AS $$ begin end; $$;


--
-- Name: trigtest(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.trigtest() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
begin
	raise notice '% % % %', TG_TABLE_NAME, TG_OP, TG_WHEN, TG_LEVEL;
	return new;
end;$$;


--
-- Name: view_trigger(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.view_trigger() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
declare
    argstr text := '';
begin
    for i in 0 .. TG_nargs - 1 loop
        if i > 0 then
            argstr := argstr || ', ';
        end if;
        argstr := argstr || TG_argv[i];
    end loop;

    raise notice '% % % % (%)', TG_TABLE_NAME, TG_WHEN, TG_OP, TG_LEVEL, argstr;

    if TG_LEVEL = 'ROW' then
        if TG_OP = 'INSERT' then
            raise NOTICE 'NEW: %', NEW;
            INSERT INTO main_table VALUES (NEW.a, NEW.b);
            RETURN NEW;
        end if;

        if TG_OP = 'UPDATE' then
            raise NOTICE 'OLD: %, NEW: %', OLD, NEW;
            UPDATE main_table SET a = NEW.a, b = NEW.b WHERE a = OLD.a AND b = OLD.b;
            if NOT FOUND then RETURN NULL; end if;
            RETURN NEW;
        end if;

        if TG_OP = 'DELETE' then
            raise NOTICE 'OLD: %', OLD;
            DELETE FROM main_table WHERE a = OLD.a AND b = OLD.b;
            if NOT FOUND then RETURN NULL; end if;
            RETURN OLD;
        end if;
    end if;

    RETURN NULL;
end;
$$;


--
-- Name: xtrig(); Type: FUNCTION; Schema: public; Owner: -
--

CREATE FUNCTION public.xtrig() RETURNS trigger
    LANGUAGE plpgsql
    AS $$
  declare
    r record;
  begin
    for r in select * from old loop
      raise info 'a=%, b=%', r.a, r.b;
    end loop;
    return NULL;
  end;
$$;


SET default_tablespace = '';

--
-- Name: fk; Type: TABLE; Schema: fkpart3; Owner: -
--

CREATE TABLE fkpart3.fk (
    a integer
)
PARTITION BY RANGE (a);


SET default_table_access_method = heap;

--
-- Name: fk1; Type: TABLE; Schema: fkpart3; Owner: -
--

CREATE TABLE fkpart3.fk1 (
    a integer
);


--
-- Name: fk2; Type: TABLE; Schema: fkpart3; Owner: -
--

CREATE TABLE fkpart3.fk2 (
    a integer
);


--
-- Name: fk3; Type: TABLE; Schema: fkpart3; Owner: -
--

CREATE TABLE fkpart3.fk3 (
    a integer
);


--
-- Name: pk; Type: TABLE; Schema: fkpart3; Owner: -
--

CREATE TABLE fkpart3.pk (
    a integer NOT NULL
)
PARTITION BY RANGE (a);


--
-- Name: pk1; Type: TABLE; Schema: fkpart3; Owner: -
--

CREATE TABLE fkpart3.pk1 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
);


--
-- Name: pk2; Type: TABLE; Schema: fkpart3; Owner: -
--

CREATE TABLE fkpart3.pk2 (
    a integer NOT NULL
);


--
-- Name: pk3; Type: TABLE; Schema: fkpart3; Owner: -
--

CREATE TABLE fkpart3.pk3 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
);


--
-- Name: pk4; Type: TABLE; Schema: fkpart3; Owner: -
--

CREATE TABLE fkpart3.pk4 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
);


--
-- Name: pk5; Type: TABLE; Schema: fkpart3; Owner: -
--

CREATE TABLE fkpart3.pk5 (
    a integer NOT NULL
)
PARTITION BY RANGE (a);


--
-- Name: pk51; Type: TABLE; Schema: fkpart3; Owner: -
--

CREATE TABLE fkpart3.pk51 (
    a integer CONSTRAINT pk5_a_not_null NOT NULL
);


--
-- Name: pk52; Type: TABLE; Schema: fkpart3; Owner: -
--

CREATE TABLE fkpart3.pk52 (
    a integer CONSTRAINT pk5_a_not_null NOT NULL
);


--
-- Name: dropfk; Type: TABLE; Schema: fkpart4; Owner: -
--

CREATE TABLE fkpart4.dropfk (
    a integer
);


--
-- Name: droppk; Type: TABLE; Schema: fkpart4; Owner: -
--

CREATE TABLE fkpart4.droppk (
    a integer NOT NULL
)
PARTITION BY RANGE (a);


--
-- Name: droppk1; Type: TABLE; Schema: fkpart4; Owner: -
--

CREATE TABLE fkpart4.droppk1 (
    a integer CONSTRAINT droppk_a_not_null NOT NULL
);


--
-- Name: droppk2; Type: TABLE; Schema: fkpart4; Owner: -
--

CREATE TABLE fkpart4.droppk2 (
    a integer CONSTRAINT droppk_a_not_null NOT NULL
)
PARTITION BY RANGE (a);


--
-- Name: droppk21; Type: TABLE; Schema: fkpart4; Owner: -
--

CREATE TABLE fkpart4.droppk21 (
    a integer CONSTRAINT droppk_a_not_null NOT NULL
);


--
-- Name: droppk2_d; Type: TABLE; Schema: fkpart4; Owner: -
--

CREATE TABLE fkpart4.droppk2_d (
    a integer CONSTRAINT droppk_a_not_null NOT NULL
);


--
-- Name: droppk_d; Type: TABLE; Schema: fkpart4; Owner: -
--

CREATE TABLE fkpart4.droppk_d (
    a integer CONSTRAINT droppk_a_not_null NOT NULL
);


--
-- Name: fk; Type: TABLE; Schema: fkpart5; Owner: -
--

CREATE TABLE fkpart5.fk (
    a integer
)
PARTITION BY LIST (a);


--
-- Name: fk1; Type: TABLE; Schema: fkpart5; Owner: -
--

CREATE TABLE fkpart5.fk1 (
    a integer
)
PARTITION BY LIST (a);


--
-- Name: fk11; Type: TABLE; Schema: fkpart5; Owner: -
--

CREATE TABLE fkpart5.fk11 (
    a integer
);


--
-- Name: fk2; Type: TABLE; Schema: fkpart5; Owner: -
--

CREATE TABLE fkpart5.fk2 (
    a integer
);


--
-- Name: fk3; Type: TABLE; Schema: fkpart5; Owner: -
--

CREATE TABLE fkpart5.fk3 (
    a integer
);


--
-- Name: fk4; Type: TABLE; Schema: fkpart5; Owner: -
--

CREATE TABLE fkpart5.fk4 (
    a integer
);


--
-- Name: pk; Type: TABLE; Schema: fkpart5; Owner: -
--

CREATE TABLE fkpart5.pk (
    a integer NOT NULL
)
PARTITION BY LIST (a);


--
-- Name: pk1; Type: TABLE; Schema: fkpart5; Owner: -
--

CREATE TABLE fkpart5.pk1 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
)
PARTITION BY LIST (a);


--
-- Name: pk11; Type: TABLE; Schema: fkpart5; Owner: -
--

CREATE TABLE fkpart5.pk11 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
);


--
-- Name: pk2; Type: TABLE; Schema: fkpart5; Owner: -
--

CREATE TABLE fkpart5.pk2 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
);


--
-- Name: pk3; Type: TABLE; Schema: fkpart5; Owner: -
--

CREATE TABLE fkpart5.pk3 (
    a integer NOT NULL
)
PARTITION BY LIST (a);


--
-- Name: pk31; Type: TABLE; Schema: fkpart5; Owner: -
--

CREATE TABLE fkpart5.pk31 (
    a integer CONSTRAINT pk3_a_not_null NOT NULL
);


--
-- Name: pk32; Type: TABLE; Schema: fkpart5; Owner: -
--

CREATE TABLE fkpart5.pk32 (
    a integer NOT NULL
);


--
-- Name: pk; Type: TABLE; Schema: fkpart6; Owner: -
--

CREATE TABLE fkpart6.pk (
    a integer NOT NULL
)
PARTITION BY RANGE (a);


--
-- Name: pk1; Type: TABLE; Schema: fkpart6; Owner: -
--

CREATE TABLE fkpart6.pk1 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
)
PARTITION BY RANGE (a);


--
-- Name: pk11; Type: TABLE; Schema: fkpart6; Owner: -
--

CREATE TABLE fkpart6.pk11 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
);


--
-- Name: pk12; Type: TABLE; Schema: fkpart6; Owner: -
--

CREATE TABLE fkpart6.pk12 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
);


--
-- Name: gtest0; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest0 (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS (55) STORED
);


--
-- Name: gtest1; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest1 (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a * 2)) STORED
);


--
-- Name: gtest10; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest10 (
    a integer NOT NULL
);


--
-- Name: gtest10a; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest10a (
    a integer NOT NULL
);


--
-- Name: gtest1_1; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest1_1 (
)
INHERITS (generated_stored_tests.gtest1);


--
-- Name: gtesty; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtesty (
    x integer,
    b integer GENERATED ALWAYS AS ((x * 22)) STORED
);


--
-- Name: gtest1_y; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest1_y (
    b integer GENERATED ALWAYS AS ((x + 1)) STORED
)
INHERITS (generated_stored_tests.gtest1, generated_stored_tests.gtesty);


--
-- Name: gtest2; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest2 (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS (NULL::integer) STORED
);


--
-- Name: gtest20; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest20 (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a * 3)) STORED,
    CONSTRAINT gtest20_b_check CHECK ((b < 50))
);


--
-- Name: gtest20a; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest20a (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a * 2)) STORED,
    c double precision DEFAULT random(),
    CONSTRAINT gtest20a_b_check CHECK ((b < 61))
);


--
-- Name: gtest20b; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest20b (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a * 2)) STORED
);


--
-- Name: gtest20c; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest20c (
    a integer,
    b integer GENERATED ALWAYS AS ((a * 2)) STORED,
    CONSTRAINT whole_row_check CHECK ((gtest20c.* IS NOT NULL))
);


--
-- Name: gtest21a; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest21a (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS (NULLIF(a, 0)) STORED NOT NULL
);


--
-- Name: gtest21b; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest21b (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS (NULLIF(a, 0)) STORED
);


--
-- Name: gtest22a; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest22a (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a / 2)) STORED
);


--
-- Name: gtest22b; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest22b (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a / 2)) STORED NOT NULL
);


--
-- Name: gtest22c; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest22c (
    a integer,
    b integer GENERATED ALWAYS AS ((a * 4)) STORED
);


--
-- Name: gtest23p; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest23p (
    x integer,
    y integer GENERATED ALWAYS AS ((x * 2)) STORED NOT NULL
);


--
-- Name: gtest23q; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest23q (
    a integer NOT NULL,
    b integer
);


--
-- Name: gtest24; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest24 (
    a integer NOT NULL,
    b generated_stored_tests.gtestdomain1 GENERATED ALWAYS AS ((a * 2)) STORED
);


--
-- Name: gtest24nn; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest24nn (
    a integer,
    b generated_stored_tests.gtestdomainnn GENERATED ALWAYS AS ((a * 2)) STORED
);


--
-- Name: gtest24r; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest24r (
    a integer NOT NULL,
    b generated_stored_tests.gtestdomain1range GENERATED ALWAYS AS (generated_stored_tests.gtestdomain1range((a)::generated_stored_tests.gtestdomain1, ((a + 5))::generated_stored_tests.gtestdomain1)) STORED
);


--
-- Name: gtest25; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest25 (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a * 3)) STORED,
    c integer DEFAULT 42,
    x integer GENERATED ALWAYS AS ((c * 4)) STORED,
    d double precision DEFAULT 101,
    y double precision GENERATED ALWAYS AS ((d * (4)::double precision)) STORED
);


--
-- Name: gtest26; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest26 (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a * 2)) STORED
);


--
-- Name: gtest27; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest27 (
    a bigint,
    b bigint,
    x bigint GENERATED ALWAYS AS (((a + b) * 2)) STORED
);


--
-- Name: gtest28a; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest28a (
    b integer,
    c integer,
    x integer GENERATED ALWAYS AS ((b * 2)) STORED
);


--
-- Name: gtest28b; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest28b (
    b integer,
    c integer,
    x integer GENERATED ALWAYS AS ((b * 2)) STORED
);


--
-- Name: gtest29; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest29 (
    b integer
);


--
-- Name: gtest3; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest3 (
    a integer,
    b integer GENERATED ALWAYS AS ((a * 3)) STORED
);


--
-- Name: gtest30; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest30 (
    a integer,
    b integer GENERATED ALWAYS AS ((a * 2)) STORED
);


--
-- Name: gtest30_1; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest30_1 (
)
INHERITS (generated_stored_tests.gtest30);


--
-- Name: gtest3a; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest3a (
    a text,
    b text GENERATED ALWAYS AS (((a || '+'::text) || a)) STORED
);


--
-- Name: gtest_parent; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest_parent (
    f1 date NOT NULL,
    f2 bigint,
    f3 bigint GENERATED ALWAYS AS ((f2 * 2)) STORED
)
PARTITION BY RANGE (f1);


--
-- Name: gtest_child; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest_child (
    f1 date CONSTRAINT gtest_parent_f1_not_null NOT NULL,
    f2 bigint,
    f3 bigint GENERATED ALWAYS AS ((f2 * 2)) STORED
);


--
-- Name: gtest_child2; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest_child2 (
    f1 date CONSTRAINT gtest_parent_f1_not_null NOT NULL,
    f2 bigint,
    f3 bigint GENERATED ALWAYS AS ((f2 * 2)) STORED
);


--
-- Name: gtest_child3; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest_child3 (
    f1 date NOT NULL,
    f2 bigint,
    f3 bigint GENERATED ALWAYS AS ((f2 * 2)) STORED
);


--
-- Name: gtest_tableoid; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtest_tableoid (
    a integer NOT NULL,
    b boolean GENERATED ALWAYS AS ((tableoid = ('generated_stored_tests.gtest_tableoid'::regclass)::oid)) STORED,
    c regclass GENERATED ALWAYS AS (tableoid) STORED
);


--
-- Name: gtestx; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtestx (
    b integer GENERATED ALWAYS AS ((a * 22)) STORED,
    x integer
)
INHERITS (generated_stored_tests.gtest1);


--
-- Name: gtestxx_1; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtestxx_1 (
    a integer NOT NULL,
    b integer
);


--
-- Name: gtestxx_3; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtestxx_3 (
    a integer NOT NULL,
    b integer
)
INHERITS (generated_stored_tests.gtest1);


--
-- Name: gtestxx_4; Type: TABLE; Schema: generated_stored_tests; Owner: -
--

CREATE TABLE generated_stored_tests.gtestxx_4 (
    a integer NOT NULL,
    b integer
)
INHERITS (generated_stored_tests.gtest1);


--
-- Name: gtest0; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest0 (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS (55)
);


--
-- Name: gtest1; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest1 (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a * 2))
);


--
-- Name: gtest10; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest10 (
    a integer NOT NULL
);


--
-- Name: gtest10a; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest10a (
    a integer NOT NULL
);


--
-- Name: gtest1_1; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest1_1 (
)
INHERITS (generated_virtual_tests.gtest1);


--
-- Name: gtesty; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtesty (
    x integer,
    b integer GENERATED ALWAYS AS ((x * 22))
);


--
-- Name: gtest1_y; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest1_y (
    b integer GENERATED ALWAYS AS ((x + 1))
)
INHERITS (generated_virtual_tests.gtest1, generated_virtual_tests.gtesty);


--
-- Name: gtest2; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest2 (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS (NULL::integer)
);


--
-- Name: gtest20; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest20 (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a * 2)),
    CONSTRAINT gtest20_b_check CHECK ((b < 50))
);


--
-- Name: gtest20a; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest20a (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a * 2)),
    c double precision DEFAULT random(),
    CONSTRAINT gtest20a_b_check CHECK ((b < 61))
);


--
-- Name: gtest20b; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest20b (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a * 2))
);


--
-- Name: gtest20c; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest20c (
    a integer,
    b integer GENERATED ALWAYS AS ((a * 2)),
    CONSTRAINT whole_row_check CHECK ((gtest20c.* IS NOT NULL))
);


--
-- Name: gtest21a; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest21a (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS (NULLIF(a, 0)) NOT NULL
);


--
-- Name: gtest21b; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest21b (
    a integer,
    b integer GENERATED ALWAYS AS (NULLIF(a, 0))
);


--
-- Name: gtest22c; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest22c (
    a integer,
    b integer GENERATED ALWAYS AS ((a * 2))
);


--
-- Name: gtest23a; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest23a (
    x integer NOT NULL,
    y integer
);


--
-- Name: gtest24at; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest24at (
    a integer NOT NULL
);


--
-- Name: gtest24ata; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest24ata (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a * 2))
);


--
-- Name: gtest25; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest25 (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a * 3)),
    c integer DEFAULT 42,
    x integer GENERATED ALWAYS AS ((c * 4)),
    d double precision DEFAULT 101,
    y double precision GENERATED ALWAYS AS ((d * (4)::double precision))
);


--
-- Name: gtest26; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest26 (
    a integer NOT NULL,
    b integer GENERATED ALWAYS AS ((a * 2))
);


--
-- Name: gtest27; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest27 (
    a bigint,
    b bigint,
    x bigint GENERATED ALWAYS AS (((a + b) * 2))
);


--
-- Name: gtest28a; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest28a (
    b integer,
    c integer,
    x integer GENERATED ALWAYS AS ((b * 2))
);


--
-- Name: gtest28b; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest28b (
    b integer,
    c integer,
    x integer GENERATED ALWAYS AS ((b * 2))
);


--
-- Name: gtest29; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest29 (
    a integer,
    b integer GENERATED ALWAYS AS ((a * 3))
);


--
-- Name: gtest3; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest3 (
    a integer,
    b integer GENERATED ALWAYS AS ((a * 3))
);


--
-- Name: gtest30; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest30 (
    a integer,
    b integer GENERATED ALWAYS AS ((a * 2))
);


--
-- Name: gtest30_1; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest30_1 (
)
INHERITS (generated_virtual_tests.gtest30);


--
-- Name: gtest3a; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest3a (
    a text,
    b text GENERATED ALWAYS AS (((a || '+'::text) || a))
);


--
-- Name: gtest_parent; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest_parent (
    f1 date NOT NULL,
    f2 bigint,
    f3 bigint GENERATED ALWAYS AS ((f2 * 2))
)
PARTITION BY RANGE (f1);


--
-- Name: gtest_child; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest_child (
    f1 date CONSTRAINT gtest_parent_f1_not_null NOT NULL,
    f2 bigint,
    f3 bigint GENERATED ALWAYS AS ((f2 * 2))
);


--
-- Name: gtest_child2; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest_child2 (
    f1 date CONSTRAINT gtest_parent_f1_not_null NOT NULL,
    f2 bigint,
    f3 bigint GENERATED ALWAYS AS ((f2 * 2))
);


--
-- Name: gtest_child3; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest_child3 (
    f1 date NOT NULL,
    f2 bigint,
    f3 bigint GENERATED ALWAYS AS ((f2 * 2))
);


--
-- Name: gtest_tableoid; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtest_tableoid (
    a integer NOT NULL,
    b boolean GENERATED ALWAYS AS ((tableoid = ('generated_virtual_tests.gtest_tableoid'::regclass)::oid)),
    c regclass GENERATED ALWAYS AS (tableoid)
);


--
-- Name: gtestnn_parent; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtestnn_parent (
    f1 integer,
    f2 bigint,
    f3 bigint GENERATED ALWAYS AS ((NULLIF(f1, 1) + NULLIF(f2, 10))) NOT NULL,
    c integer GENERATED ALWAYS AS ((NULLIF(f1, 4) + NULLIF(f2, 6))) NOT NULL
)
PARTITION BY RANGE (f1);


--
-- Name: gtestnn_child; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtestnn_child (
    f1 integer,
    f2 bigint,
    f3 bigint GENERATED ALWAYS AS ((NULLIF(f1, 1) + NULLIF(f2, 10))) CONSTRAINT gtestnn_parent_f3_not_null NOT NULL,
    c integer GENERATED ALWAYS AS ((NULLIF(f1, 4) + NULLIF(f2, 6))) CONSTRAINT gtestnn_parent_c_not_null NOT NULL
);


--
-- Name: gtestnn_childdef; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtestnn_childdef (
    f1 integer,
    f2 bigint,
    f3 bigint GENERATED ALWAYS AS ((NULLIF(f1, 1) + NULLIF(f2, 10))) CONSTRAINT gtestnn_parent_f3_not_null NOT NULL,
    c integer GENERATED ALWAYS AS ((NULLIF(f1, 4) + NULLIF(f2, 6))) CONSTRAINT gtestnn_parent_c_not_null NOT NULL
);


--
-- Name: gtestx; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtestx (
    b integer GENERATED ALWAYS AS ((a * 22)),
    x integer
)
INHERITS (generated_virtual_tests.gtest1);


--
-- Name: gtestxx_1; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtestxx_1 (
    a integer NOT NULL,
    b integer
);


--
-- Name: gtestxx_3; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtestxx_3 (
    a integer NOT NULL,
    b integer
)
INHERITS (generated_virtual_tests.gtest1);


--
-- Name: gtestxx_4; Type: TABLE; Schema: generated_virtual_tests; Owner: -
--

CREATE TABLE generated_virtual_tests.gtestxx_4 (
    a integer NOT NULL,
    b integer
)
INHERITS (generated_virtual_tests.gtest1);


--
-- Name: mvtest_t; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.mvtest_t (
    id integer NOT NULL,
    type text NOT NULL,
    amt numeric NOT NULL
);


--
-- Name: mvtest_tv; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.mvtest_tv AS
 SELECT type,
    sum(amt) AS totamt
   FROM public.mvtest_t
  GROUP BY type;


--
-- Name: mvtest_tvm; Type: MATERIALIZED VIEW; Schema: mvtest_mvschema; Owner: -
--

CREATE MATERIALIZED VIEW mvtest_mvschema.mvtest_tvm AS
 SELECT type,
    totamt
   FROM public.mvtest_tv
  ORDER BY type
  WITH NO DATA;


--
-- Name: a; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.a (
    aa integer
);


--
-- Name: alter_idx_rename_test_parted_2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.alter_idx_rename_test_parted_2 (
    a integer
)
PARTITION BY LIST (a);


--
-- Name: array_index_op_test; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.array_index_op_test (
    seqno integer,
    i integer[],
    t text[]
);


--
-- Name: atcomp_inc; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.atcomp_inc (
    c1 integer,
    c2 integer,
    c3 integer
);
ALTER TABLE ONLY public.atcomp_inc ALTER COLUMN c2 SET (n_distinct_inherited=-0.5);


--
-- Name: atcomp_inc_ref; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.atcomp_inc_ref (
    rownum text,
    r public.atcomp_inc
);


--
-- Name: atnnparted; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.atnnparted (
    id integer,
    col1 integer
)
PARTITION BY LIST (id);


--
-- Name: atnnpart1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.atnnpart1 (
    col1 integer,
    id integer CONSTRAINT another_constr NOT NULL
);


--
-- Name: atnotnull1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.atnotnull1 (
    a integer NOT NULL,
    b integer NOT NULL,
    c integer NOT NULL
);


--
-- Name: attach_parted; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attach_parted (
    a integer,
    b integer
)
PARTITION BY LIST (b);


--
-- Name: attach_parted_part1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attach_parted_part1 (
    a integer,
    b integer
);


--
-- Name: attdrop_mid; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attdrop_mid (
    m1 integer,
    m4 double precision
);


--
-- Name: attdrop_tail; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attdrop_tail (
    t1 integer,
    t2 text
);


--
-- Name: attdrop_toadd; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attdrop_toadd (
    a1 integer,
    a3 integer
);


--
-- Name: attdrop_tozero; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attdrop_tozero (
);


--
-- Name: attdrop_test; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attdrop_test (
    key text,
    tail public.attdrop_tail,
    mid public.attdrop_mid,
    tozero public.attdrop_tozero,
    toadd public.attdrop_toadd
);
ALTER TABLE ONLY public.attdrop_test ALTER COLUMN key SET (n_distinct=100);
ALTER TABLE ONLY public.attdrop_test ALTER COLUMN toadd SET (n_distinct=99);


--
-- Name: attview_ref; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.attview_ref (
    key text,
    av public.attview,
    avw public.attview_wrap
);


--
-- Name: b; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.b (
    bb text
)
INHERITS (public.a);


--
-- Name: bar1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.bar1 (
    a integer,
    b integer DEFAULT 1 NOT NULL
)
PARTITION BY RANGE (a);


--
-- Name: bar2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.bar2 (
    a integer,
    b integer DEFAULT 1 NOT NULL
);


--
-- Name: c; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.c (
    cc text
)
INHERITS (public.a);


--
-- Name: pp1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.pp1 (
    f1 integer NOT NULL
);


--
-- Name: cc1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cc1 (
    f2 text,
    f3 integer,
    a2 integer
)
INHERITS (public.pp1);


--
-- Name: cc2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cc2 (
    f4 double precision
)
INHERITS (public.pp1, public.cc1);


--
-- Name: char_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.char_tbl (
    f1 character(4)
);


--
-- Name: check2_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.check2_tbl (
    x integer,
    y text,
    z integer,
    CONSTRAINT sequence_con CHECK (((x > 3) AND (y <> 'check failed'::text) AND (z < 8)))
);


--
-- Name: check_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.check_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: check_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.check_tbl (
    x integer,
    CONSTRAINT check_con CHECK ((x > 3))
);


--
-- Name: cnn_uq; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.cnn_uq (
    a integer
);


--
-- Name: comment_test; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.comment_test (
    id text CONSTRAINT id_notnull_constraint NOT NULL,
    positive_col bigint,
    indexed_col text,
    CONSTRAINT comment_test_positive_col_check CHECK ((positive_col > 0))
);


--
-- Name: COLUMN comment_test.id; Type: COMMENT; Schema: public; Owner: -
--

COMMENT ON COLUMN public.comment_test.id IS 'Column ''id'' on comment_test';


--
-- Name: CONSTRAINT id_notnull_constraint ON comment_test; Type: COMMENT; Schema: public; Owner: -
--

COMMENT ON CONSTRAINT id_notnull_constraint ON public.comment_test IS 'NOT NULL constraint of comment_test';


--
-- Name: CONSTRAINT comment_test_positive_col_check ON comment_test; Type: COMMENT; Schema: public; Owner: -
--

COMMENT ON CONSTRAINT comment_test_positive_col_check ON public.comment_test IS 'CHECK constraint on comment_test.positive_col';


--
-- Name: comment_test_child; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.comment_test_child (
    id text
);


--
-- Name: COLUMN comment_test_child.id; Type: COMMENT; Schema: public; Owner: -
--

COMMENT ON COLUMN public.comment_test_child.id IS 'Column ''id'' on comment_test_child';


--
-- Name: constr_parent; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.constr_parent (
    a integer
);


--
-- Name: constr_child; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.constr_child (
    a integer CONSTRAINT constr_parent_a_not_null NOT NULL
)
INHERITS (public.constr_parent);


--
-- Name: constr_parent2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.constr_parent2 (
    a integer
);


--
-- Name: constr_child2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.constr_child2 (
    CONSTRAINT constr_parent2_a_not_null NOT NULL a
)
INHERITS (public.constr_parent2);


--
-- Name: CONSTRAINT constr_parent2_a_not_null ON constr_child2; Type: COMMENT; Schema: public; Owner: -
--

COMMENT ON CONSTRAINT constr_parent2_a_not_null ON public.constr_child2 IS 'this constraint is valid';


--
-- Name: constr_parent3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.constr_parent3 (
    a integer NOT NULL
);


--
-- Name: constr_child3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.constr_child3 (
)
INHERITS (public.constr_parent2, public.constr_parent3);


--
-- Name: copy_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.copy_tbl (
    x integer,
    y text,
    z integer,
    CONSTRAINT copy_con CHECK (((x > 3) AND (y <> 'check failed'::text) AND (x < 7)))
);


--
-- Name: covidxpart; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.covidxpart (
    a integer,
    b integer
)
PARTITION BY LIST (a);


--
-- Name: covidxpart1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.covidxpart1 (
    a integer,
    b integer
);


--
-- Name: covidxpart2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.covidxpart2 (
    a integer,
    b integer
);


--
-- Name: covidxpart3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.covidxpart3 (
    b integer,
    a integer
);


--
-- Name: covidxpart4; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.covidxpart4 (
    b integer,
    a integer
);


--
-- Name: d; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.d (
    dd text
)
INHERITS (public.b, public.c, public.a);


--
-- Name: datdba_only; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.datdba_only (
);


--
-- Name: default_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.default_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: default_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.default_tbl (
    i integer DEFAULT 100,
    x text DEFAULT 'vadim'::text,
    f double precision DEFAULT 123.456
);


--
-- Name: defaultexpr_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.defaultexpr_tbl (
    i1 integer DEFAULT (100 + ((200 - 199) * 2)),
    i2 integer DEFAULT nextval('public.default_seq'::regclass)
);


--
-- Name: defpart_attach_test_2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.defpart_attach_test_2 (
    a integer
);


--
-- Name: depth0; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.depth0 (
    c text
);


--
-- Name: depth1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.depth1 (
    c text
)
INHERITS (public.depth0);


--
-- Name: depth2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.depth2 (
)
INHERITS (public.depth1);


--
-- Name: domain_test; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.domain_test (
    a integer,
    b integer
);


--
-- Name: domcontest; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.domcontest (
    col1 public.con
);


--
-- Name: domnotnull; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.domnotnull (
);


--
-- Name: domtab; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.domtab (
    col1 integer
);


--
-- Name: domview; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.domview AS
 SELECT (col1)::public.dom AS col1
   FROM public.domtab;


--
-- Name: dropcolumn; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dropcolumn (
    b integer
);


--
-- Name: dropcolumnchild; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dropcolumnchild (
    e integer
)
INHERITS (public.dropcolumn);


--
-- Name: dropcolumnanother; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dropcolumnanother (
    d integer
)
INHERITS (public.dropcolumnchild);


--
-- Name: dropcolumnexists; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dropcolumnexists (
);


--
-- Name: dupindexcols; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.dupindexcols (
    id integer,
    f1 text COLLATE pg_catalog."C"
);


--
-- Name: person; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.person (
    name text,
    age integer,
    location point
);


--
-- Name: emp; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.emp (
    salary integer,
    manager name
)
INHERITS (public.person);


--
-- Name: emp1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.emp1 (
    id integer NOT NULL,
    code integer
);


--
-- Name: emp1_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.emp1_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: emp1_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.emp1_id_seq OWNED BY public.emp1.id;


--
-- Name: extra_wide_table; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.extra_wide_table (
    firstc text,
    c1 boolean,
    c2 boolean,
    c3 boolean,
    c4 boolean,
    c5 boolean,
    c6 boolean,
    c7 boolean,
    c8 boolean,
    c9 boolean,
    c10 boolean,
    c11 boolean,
    c12 boolean,
    c13 boolean,
    c14 boolean,
    c15 boolean,
    c16 boolean,
    c17 boolean,
    c18 boolean,
    c19 boolean,
    c20 boolean,
    c21 boolean,
    c22 boolean,
    c23 boolean,
    c24 boolean,
    c25 boolean,
    c26 boolean,
    c27 boolean,
    c28 boolean,
    c29 boolean,
    c30 boolean,
    c31 boolean,
    c32 boolean,
    c33 boolean,
    c34 boolean,
    c35 boolean,
    c36 boolean,
    c37 boolean,
    c38 boolean,
    c39 boolean,
    c40 boolean,
    c41 boolean,
    c42 boolean,
    c43 boolean,
    c44 boolean,
    c45 boolean,
    c46 boolean,
    c47 boolean,
    c48 boolean,
    c49 boolean,
    c50 boolean,
    c51 boolean,
    c52 boolean,
    c53 boolean,
    c54 boolean,
    c55 boolean,
    c56 boolean,
    c57 boolean,
    c58 boolean,
    c59 boolean,
    c60 boolean,
    c61 boolean,
    c62 boolean,
    c63 boolean,
    c64 boolean,
    c65 boolean,
    c66 boolean,
    c67 boolean,
    c68 boolean,
    c69 boolean,
    c70 boolean,
    c71 boolean,
    c72 boolean,
    c73 boolean,
    c74 boolean,
    c75 boolean,
    c76 boolean,
    c77 boolean,
    c78 boolean,
    c79 boolean,
    c80 boolean,
    c81 boolean,
    c82 boolean,
    c83 boolean,
    c84 boolean,
    c85 boolean,
    c86 boolean,
    c87 boolean,
    c88 boolean,
    c89 boolean,
    c90 boolean,
    c91 boolean,
    c92 boolean,
    c93 boolean,
    c94 boolean,
    c95 boolean,
    c96 boolean,
    c97 boolean,
    c98 boolean,
    c99 boolean,
    c100 boolean,
    c101 boolean,
    c102 boolean,
    c103 boolean,
    c104 boolean,
    c105 boolean,
    c106 boolean,
    c107 boolean,
    c108 boolean,
    c109 boolean,
    c110 boolean,
    c111 boolean,
    c112 boolean,
    c113 boolean,
    c114 boolean,
    c115 boolean,
    c116 boolean,
    c117 boolean,
    c118 boolean,
    c119 boolean,
    c120 boolean,
    c121 boolean,
    c122 boolean,
    c123 boolean,
    c124 boolean,
    c125 boolean,
    c126 boolean,
    c127 boolean,
    c128 boolean,
    c129 boolean,
    c130 boolean,
    c131 boolean,
    c132 boolean,
    c133 boolean,
    c134 boolean,
    c135 boolean,
    c136 boolean,
    c137 boolean,
    c138 boolean,
    c139 boolean,
    c140 boolean,
    c141 boolean,
    c142 boolean,
    c143 boolean,
    c144 boolean,
    c145 boolean,
    c146 boolean,
    c147 boolean,
    c148 boolean,
    c149 boolean,
    c150 boolean,
    c151 boolean,
    c152 boolean,
    c153 boolean,
    c154 boolean,
    c155 boolean,
    c156 boolean,
    c157 boolean,
    c158 boolean,
    c159 boolean,
    c160 boolean,
    c161 boolean,
    c162 boolean,
    c163 boolean,
    c164 boolean,
    c165 boolean,
    c166 boolean,
    c167 boolean,
    c168 boolean,
    c169 boolean,
    c170 boolean,
    c171 boolean,
    c172 boolean,
    c173 boolean,
    c174 boolean,
    c175 boolean,
    c176 boolean,
    c177 boolean,
    c178 boolean,
    c179 boolean,
    c180 boolean,
    c181 boolean,
    c182 boolean,
    c183 boolean,
    c184 boolean,
    c185 boolean,
    c186 boolean,
    c187 boolean,
    c188 boolean,
    c189 boolean,
    c190 boolean,
    c191 boolean,
    c192 boolean,
    c193 boolean,
    c194 boolean,
    c195 boolean,
    c196 boolean,
    c197 boolean,
    c198 boolean,
    c199 boolean,
    c200 boolean,
    c201 boolean,
    c202 boolean,
    c203 boolean,
    c204 boolean,
    c205 boolean,
    c206 boolean,
    c207 boolean,
    c208 boolean,
    c209 boolean,
    c210 boolean,
    c211 boolean,
    c212 boolean,
    c213 boolean,
    c214 boolean,
    c215 boolean,
    c216 boolean,
    c217 boolean,
    c218 boolean,
    c219 boolean,
    c220 boolean,
    c221 boolean,
    c222 boolean,
    c223 boolean,
    c224 boolean,
    c225 boolean,
    c226 boolean,
    c227 boolean,
    c228 boolean,
    c229 boolean,
    c230 boolean,
    c231 boolean,
    c232 boolean,
    c233 boolean,
    c234 boolean,
    c235 boolean,
    c236 boolean,
    c237 boolean,
    c238 boolean,
    c239 boolean,
    c240 boolean,
    c241 boolean,
    c242 boolean,
    c243 boolean,
    c244 boolean,
    c245 boolean,
    c246 boolean,
    c247 boolean,
    c248 boolean,
    c249 boolean,
    c250 boolean,
    c251 boolean,
    c252 boolean,
    c253 boolean,
    c254 boolean,
    c255 boolean,
    c256 boolean,
    c257 boolean,
    c258 boolean,
    c259 boolean,
    c260 boolean,
    c261 boolean,
    c262 boolean,
    c263 boolean,
    c264 boolean,
    c265 boolean,
    c266 boolean,
    c267 boolean,
    c268 boolean,
    c269 boolean,
    c270 boolean,
    c271 boolean,
    c272 boolean,
    c273 boolean,
    c274 boolean,
    c275 boolean,
    c276 boolean,
    c277 boolean,
    c278 boolean,
    c279 boolean,
    c280 boolean,
    c281 boolean,
    c282 boolean,
    c283 boolean,
    c284 boolean,
    c285 boolean,
    c286 boolean,
    c287 boolean,
    c288 boolean,
    c289 boolean,
    c290 boolean,
    c291 boolean,
    c292 boolean,
    c293 boolean,
    c294 boolean,
    c295 boolean,
    c296 boolean,
    c297 boolean,
    c298 boolean,
    c299 boolean,
    c300 boolean,
    c301 boolean,
    c302 boolean,
    c303 boolean,
    c304 boolean,
    c305 boolean,
    c306 boolean,
    c307 boolean,
    c308 boolean,
    c309 boolean,
    c310 boolean,
    c311 boolean,
    c312 boolean,
    c313 boolean,
    c314 boolean,
    c315 boolean,
    c316 boolean,
    c317 boolean,
    c318 boolean,
    c319 boolean,
    c320 boolean,
    c321 boolean,
    c322 boolean,
    c323 boolean,
    c324 boolean,
    c325 boolean,
    c326 boolean,
    c327 boolean,
    c328 boolean,
    c329 boolean,
    c330 boolean,
    c331 boolean,
    c332 boolean,
    c333 boolean,
    c334 boolean,
    c335 boolean,
    c336 boolean,
    c337 boolean,
    c338 boolean,
    c339 boolean,
    c340 boolean,
    c341 boolean,
    c342 boolean,
    c343 boolean,
    c344 boolean,
    c345 boolean,
    c346 boolean,
    c347 boolean,
    c348 boolean,
    c349 boolean,
    c350 boolean,
    c351 boolean,
    c352 boolean,
    c353 boolean,
    c354 boolean,
    c355 boolean,
    c356 boolean,
    c357 boolean,
    c358 boolean,
    c359 boolean,
    c360 boolean,
    c361 boolean,
    c362 boolean,
    c363 boolean,
    c364 boolean,
    c365 boolean,
    c366 boolean,
    c367 boolean,
    c368 boolean,
    c369 boolean,
    c370 boolean,
    c371 boolean,
    c372 boolean,
    c373 boolean,
    c374 boolean,
    c375 boolean,
    c376 boolean,
    c377 boolean,
    c378 boolean,
    c379 boolean,
    c380 boolean,
    c381 boolean,
    c382 boolean,
    c383 boolean,
    c384 boolean,
    c385 boolean,
    c386 boolean,
    c387 boolean,
    c388 boolean,
    c389 boolean,
    c390 boolean,
    c391 boolean,
    c392 boolean,
    c393 boolean,
    c394 boolean,
    c395 boolean,
    c396 boolean,
    c397 boolean,
    c398 boolean,
    c399 boolean,
    c400 boolean,
    c401 boolean,
    c402 boolean,
    c403 boolean,
    c404 boolean,
    c405 boolean,
    c406 boolean,
    c407 boolean,
    c408 boolean,
    c409 boolean,
    c410 boolean,
    c411 boolean,
    c412 boolean,
    c413 boolean,
    c414 boolean,
    c415 boolean,
    c416 boolean,
    c417 boolean,
    c418 boolean,
    c419 boolean,
    c420 boolean,
    c421 boolean,
    c422 boolean,
    c423 boolean,
    c424 boolean,
    c425 boolean,
    c426 boolean,
    c427 boolean,
    c428 boolean,
    c429 boolean,
    c430 boolean,
    c431 boolean,
    c432 boolean,
    c433 boolean,
    c434 boolean,
    c435 boolean,
    c436 boolean,
    c437 boolean,
    c438 boolean,
    c439 boolean,
    c440 boolean,
    c441 boolean,
    c442 boolean,
    c443 boolean,
    c444 boolean,
    c445 boolean,
    c446 boolean,
    c447 boolean,
    c448 boolean,
    c449 boolean,
    c450 boolean,
    c451 boolean,
    c452 boolean,
    c453 boolean,
    c454 boolean,
    c455 boolean,
    c456 boolean,
    c457 boolean,
    c458 boolean,
    c459 boolean,
    c460 boolean,
    c461 boolean,
    c462 boolean,
    c463 boolean,
    c464 boolean,
    c465 boolean,
    c466 boolean,
    c467 boolean,
    c468 boolean,
    c469 boolean,
    c470 boolean,
    c471 boolean,
    c472 boolean,
    c473 boolean,
    c474 boolean,
    c475 boolean,
    c476 boolean,
    c477 boolean,
    c478 boolean,
    c479 boolean,
    c480 boolean,
    c481 boolean,
    c482 boolean,
    c483 boolean,
    c484 boolean,
    c485 boolean,
    c486 boolean,
    c487 boolean,
    c488 boolean,
    c489 boolean,
    c490 boolean,
    c491 boolean,
    c492 boolean,
    c493 boolean,
    c494 boolean,
    c495 boolean,
    c496 boolean,
    c497 boolean,
    c498 boolean,
    c499 boolean,
    c500 boolean,
    c501 boolean,
    c502 boolean,
    c503 boolean,
    c504 boolean,
    c505 boolean,
    c506 boolean,
    c507 boolean,
    c508 boolean,
    c509 boolean,
    c510 boolean,
    c511 boolean,
    c512 boolean,
    c513 boolean,
    c514 boolean,
    c515 boolean,
    c516 boolean,
    c517 boolean,
    c518 boolean,
    c519 boolean,
    c520 boolean,
    c521 boolean,
    c522 boolean,
    c523 boolean,
    c524 boolean,
    c525 boolean,
    c526 boolean,
    c527 boolean,
    c528 boolean,
    c529 boolean,
    c530 boolean,
    c531 boolean,
    c532 boolean,
    c533 boolean,
    c534 boolean,
    c535 boolean,
    c536 boolean,
    c537 boolean,
    c538 boolean,
    c539 boolean,
    c540 boolean,
    c541 boolean,
    c542 boolean,
    c543 boolean,
    c544 boolean,
    c545 boolean,
    c546 boolean,
    c547 boolean,
    c548 boolean,
    c549 boolean,
    c550 boolean,
    c551 boolean,
    c552 boolean,
    c553 boolean,
    c554 boolean,
    c555 boolean,
    c556 boolean,
    c557 boolean,
    c558 boolean,
    c559 boolean,
    c560 boolean,
    c561 boolean,
    c562 boolean,
    c563 boolean,
    c564 boolean,
    c565 boolean,
    c566 boolean,
    c567 boolean,
    c568 boolean,
    c569 boolean,
    c570 boolean,
    c571 boolean,
    c572 boolean,
    c573 boolean,
    c574 boolean,
    c575 boolean,
    c576 boolean,
    c577 boolean,
    c578 boolean,
    c579 boolean,
    c580 boolean,
    c581 boolean,
    c582 boolean,
    c583 boolean,
    c584 boolean,
    c585 boolean,
    c586 boolean,
    c587 boolean,
    c588 boolean,
    c589 boolean,
    c590 boolean,
    c591 boolean,
    c592 boolean,
    c593 boolean,
    c594 boolean,
    c595 boolean,
    c596 boolean,
    c597 boolean,
    c598 boolean,
    c599 boolean,
    c600 boolean,
    c601 boolean,
    c602 boolean,
    c603 boolean,
    c604 boolean,
    c605 boolean,
    c606 boolean,
    c607 boolean,
    c608 boolean,
    c609 boolean,
    c610 boolean,
    c611 boolean,
    c612 boolean,
    c613 boolean,
    c614 boolean,
    c615 boolean,
    c616 boolean,
    c617 boolean,
    c618 boolean,
    c619 boolean,
    c620 boolean,
    c621 boolean,
    c622 boolean,
    c623 boolean,
    c624 boolean,
    c625 boolean,
    c626 boolean,
    c627 boolean,
    c628 boolean,
    c629 boolean,
    c630 boolean,
    c631 boolean,
    c632 boolean,
    c633 boolean,
    c634 boolean,
    c635 boolean,
    c636 boolean,
    c637 boolean,
    c638 boolean,
    c639 boolean,
    c640 boolean,
    c641 boolean,
    c642 boolean,
    c643 boolean,
    c644 boolean,
    c645 boolean,
    c646 boolean,
    c647 boolean,
    c648 boolean,
    c649 boolean,
    c650 boolean,
    c651 boolean,
    c652 boolean,
    c653 boolean,
    c654 boolean,
    c655 boolean,
    c656 boolean,
    c657 boolean,
    c658 boolean,
    c659 boolean,
    c660 boolean,
    c661 boolean,
    c662 boolean,
    c663 boolean,
    c664 boolean,
    c665 boolean,
    c666 boolean,
    c667 boolean,
    c668 boolean,
    c669 boolean,
    c670 boolean,
    c671 boolean,
    c672 boolean,
    c673 boolean,
    c674 boolean,
    c675 boolean,
    c676 boolean,
    c677 boolean,
    c678 boolean,
    c679 boolean,
    c680 boolean,
    c681 boolean,
    c682 boolean,
    c683 boolean,
    c684 boolean,
    c685 boolean,
    c686 boolean,
    c687 boolean,
    c688 boolean,
    c689 boolean,
    c690 boolean,
    c691 boolean,
    c692 boolean,
    c693 boolean,
    c694 boolean,
    c695 boolean,
    c696 boolean,
    c697 boolean,
    c698 boolean,
    c699 boolean,
    c700 boolean,
    c701 boolean,
    c702 boolean,
    c703 boolean,
    c704 boolean,
    c705 boolean,
    c706 boolean,
    c707 boolean,
    c708 boolean,
    c709 boolean,
    c710 boolean,
    c711 boolean,
    c712 boolean,
    c713 boolean,
    c714 boolean,
    c715 boolean,
    c716 boolean,
    c717 boolean,
    c718 boolean,
    c719 boolean,
    c720 boolean,
    c721 boolean,
    c722 boolean,
    c723 boolean,
    c724 boolean,
    c725 boolean,
    c726 boolean,
    c727 boolean,
    c728 boolean,
    c729 boolean,
    c730 boolean,
    c731 boolean,
    c732 boolean,
    c733 boolean,
    c734 boolean,
    c735 boolean,
    c736 boolean,
    c737 boolean,
    c738 boolean,
    c739 boolean,
    c740 boolean,
    c741 boolean,
    c742 boolean,
    c743 boolean,
    c744 boolean,
    c745 boolean,
    c746 boolean,
    c747 boolean,
    c748 boolean,
    c749 boolean,
    c750 boolean,
    c751 boolean,
    c752 boolean,
    c753 boolean,
    c754 boolean,
    c755 boolean,
    c756 boolean,
    c757 boolean,
    c758 boolean,
    c759 boolean,
    c760 boolean,
    c761 boolean,
    c762 boolean,
    c763 boolean,
    c764 boolean,
    c765 boolean,
    c766 boolean,
    c767 boolean,
    c768 boolean,
    c769 boolean,
    c770 boolean,
    c771 boolean,
    c772 boolean,
    c773 boolean,
    c774 boolean,
    c775 boolean,
    c776 boolean,
    c777 boolean,
    c778 boolean,
    c779 boolean,
    c780 boolean,
    c781 boolean,
    c782 boolean,
    c783 boolean,
    c784 boolean,
    c785 boolean,
    c786 boolean,
    c787 boolean,
    c788 boolean,
    c789 boolean,
    c790 boolean,
    c791 boolean,
    c792 boolean,
    c793 boolean,
    c794 boolean,
    c795 boolean,
    c796 boolean,
    c797 boolean,
    c798 boolean,
    c799 boolean,
    c800 boolean,
    c801 boolean,
    c802 boolean,
    c803 boolean,
    c804 boolean,
    c805 boolean,
    c806 boolean,
    c807 boolean,
    c808 boolean,
    c809 boolean,
    c810 boolean,
    c811 boolean,
    c812 boolean,
    c813 boolean,
    c814 boolean,
    c815 boolean,
    c816 boolean,
    c817 boolean,
    c818 boolean,
    c819 boolean,
    c820 boolean,
    c821 boolean,
    c822 boolean,
    c823 boolean,
    c824 boolean,
    c825 boolean,
    c826 boolean,
    c827 boolean,
    c828 boolean,
    c829 boolean,
    c830 boolean,
    c831 boolean,
    c832 boolean,
    c833 boolean,
    c834 boolean,
    c835 boolean,
    c836 boolean,
    c837 boolean,
    c838 boolean,
    c839 boolean,
    c840 boolean,
    c841 boolean,
    c842 boolean,
    c843 boolean,
    c844 boolean,
    c845 boolean,
    c846 boolean,
    c847 boolean,
    c848 boolean,
    c849 boolean,
    c850 boolean,
    c851 boolean,
    c852 boolean,
    c853 boolean,
    c854 boolean,
    c855 boolean,
    c856 boolean,
    c857 boolean,
    c858 boolean,
    c859 boolean,
    c860 boolean,
    c861 boolean,
    c862 boolean,
    c863 boolean,
    c864 boolean,
    c865 boolean,
    c866 boolean,
    c867 boolean,
    c868 boolean,
    c869 boolean,
    c870 boolean,
    c871 boolean,
    c872 boolean,
    c873 boolean,
    c874 boolean,
    c875 boolean,
    c876 boolean,
    c877 boolean,
    c878 boolean,
    c879 boolean,
    c880 boolean,
    c881 boolean,
    c882 boolean,
    c883 boolean,
    c884 boolean,
    c885 boolean,
    c886 boolean,
    c887 boolean,
    c888 boolean,
    c889 boolean,
    c890 boolean,
    c891 boolean,
    c892 boolean,
    c893 boolean,
    c894 boolean,
    c895 boolean,
    c896 boolean,
    c897 boolean,
    c898 boolean,
    c899 boolean,
    c900 boolean,
    c901 boolean,
    c902 boolean,
    c903 boolean,
    c904 boolean,
    c905 boolean,
    c906 boolean,
    c907 boolean,
    c908 boolean,
    c909 boolean,
    c910 boolean,
    c911 boolean,
    c912 boolean,
    c913 boolean,
    c914 boolean,
    c915 boolean,
    c916 boolean,
    c917 boolean,
    c918 boolean,
    c919 boolean,
    c920 boolean,
    c921 boolean,
    c922 boolean,
    c923 boolean,
    c924 boolean,
    c925 boolean,
    c926 boolean,
    c927 boolean,
    c928 boolean,
    c929 boolean,
    c930 boolean,
    c931 boolean,
    c932 boolean,
    c933 boolean,
    c934 boolean,
    c935 boolean,
    c936 boolean,
    c937 boolean,
    c938 boolean,
    c939 boolean,
    c940 boolean,
    c941 boolean,
    c942 boolean,
    c943 boolean,
    c944 boolean,
    c945 boolean,
    c946 boolean,
    c947 boolean,
    c948 boolean,
    c949 boolean,
    c950 boolean,
    c951 boolean,
    c952 boolean,
    c953 boolean,
    c954 boolean,
    c955 boolean,
    c956 boolean,
    c957 boolean,
    c958 boolean,
    c959 boolean,
    c960 boolean,
    c961 boolean,
    c962 boolean,
    c963 boolean,
    c964 boolean,
    c965 boolean,
    c966 boolean,
    c967 boolean,
    c968 boolean,
    c969 boolean,
    c970 boolean,
    c971 boolean,
    c972 boolean,
    c973 boolean,
    c974 boolean,
    c975 boolean,
    c976 boolean,
    c977 boolean,
    c978 boolean,
    c979 boolean,
    c980 boolean,
    c981 boolean,
    c982 boolean,
    c983 boolean,
    c984 boolean,
    c985 boolean,
    c986 boolean,
    c987 boolean,
    c988 boolean,
    c989 boolean,
    c990 boolean,
    c991 boolean,
    c992 boolean,
    c993 boolean,
    c994 boolean,
    c995 boolean,
    c996 boolean,
    c997 boolean,
    c998 boolean,
    c999 boolean,
    c1000 boolean,
    c1001 boolean,
    c1002 boolean,
    c1003 boolean,
    c1004 boolean,
    c1005 boolean,
    c1006 boolean,
    c1007 boolean,
    c1008 boolean,
    c1009 boolean,
    c1010 boolean,
    c1011 boolean,
    c1012 boolean,
    c1013 boolean,
    c1014 boolean,
    c1015 boolean,
    c1016 boolean,
    c1017 boolean,
    c1018 boolean,
    c1019 boolean,
    c1020 boolean,
    c1021 boolean,
    c1022 boolean,
    c1023 boolean,
    c1024 boolean,
    c1025 boolean,
    c1026 boolean,
    c1027 boolean,
    c1028 boolean,
    c1029 boolean,
    c1030 boolean,
    c1031 boolean,
    c1032 boolean,
    c1033 boolean,
    c1034 boolean,
    c1035 boolean,
    c1036 boolean,
    c1037 boolean,
    c1038 boolean,
    c1039 boolean,
    c1040 boolean,
    c1041 boolean,
    c1042 boolean,
    c1043 boolean,
    c1044 boolean,
    c1045 boolean,
    c1046 boolean,
    c1047 boolean,
    c1048 boolean,
    c1049 boolean,
    c1050 boolean,
    c1051 boolean,
    c1052 boolean,
    c1053 boolean,
    c1054 boolean,
    c1055 boolean,
    c1056 boolean,
    c1057 boolean,
    c1058 boolean,
    c1059 boolean,
    c1060 boolean,
    c1061 boolean,
    c1062 boolean,
    c1063 boolean,
    c1064 boolean,
    c1065 boolean,
    c1066 boolean,
    c1067 boolean,
    c1068 boolean,
    c1069 boolean,
    c1070 boolean,
    c1071 boolean,
    c1072 boolean,
    c1073 boolean,
    c1074 boolean,
    c1075 boolean,
    c1076 boolean,
    c1077 boolean,
    c1078 boolean,
    c1079 boolean,
    c1080 boolean,
    c1081 boolean,
    c1082 boolean,
    c1083 boolean,
    c1084 boolean,
    c1085 boolean,
    c1086 boolean,
    c1087 boolean,
    c1088 boolean,
    c1089 boolean,
    c1090 boolean,
    c1091 boolean,
    c1092 boolean,
    c1093 boolean,
    c1094 boolean,
    c1095 boolean,
    c1096 boolean,
    c1097 boolean,
    c1098 boolean,
    c1099 boolean,
    c1100 boolean,
    lastc text
);


--
-- Name: fast_emp4000; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fast_emp4000 (
    home_base box
);


--
-- Name: fk_notpartitioned_pk; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_notpartitioned_pk (
    a integer NOT NULL,
    b integer NOT NULL
);


--
-- Name: fk_partitioned_fk; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_partitioned_fk (
    a integer DEFAULT 2501,
    b integer DEFAULT 142857
)
PARTITION BY LIST (a);


--
-- Name: fk_partitioned_fk_1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_partitioned_fk_1 (
    a integer DEFAULT 2501,
    b integer DEFAULT 142857
);


--
-- Name: fk_partitioned_fk_2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_partitioned_fk_2 (
    a integer DEFAULT NULL,
    b integer DEFAULT NULL
)
PARTITION BY RANGE (b);


--
-- Name: fk_partitioned_fk_2_1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_partitioned_fk_2_1 (
    a integer,
    b integer
);


--
-- Name: fk_partitioned_fk_2_2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_partitioned_fk_2_2 (
    a integer,
    b integer
);


--
-- Name: fk_partitioned_fk_3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_partitioned_fk_3 (
    a integer DEFAULT NULL,
    b integer DEFAULT NULL
);


--
-- Name: fk_partitioned_fk_4; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_partitioned_fk_4 (
    a integer DEFAULT NULL,
    b integer DEFAULT NULL
)
PARTITION BY RANGE (b, a);


--
-- Name: fk_partitioned_fk_4_1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_partitioned_fk_4_1 (
    a integer,
    b integer
);


--
-- Name: fk_partitioned_fk_4_2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_partitioned_fk_4_2 (
    a integer,
    b integer
);


--
-- Name: fk_partitioned_fk_5; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_partitioned_fk_5 (
    a integer DEFAULT NULL,
    b integer DEFAULT NULL
)
PARTITION BY RANGE (a);


--
-- Name: fk_partitioned_fk_5_1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.fk_partitioned_fk_5_1 (
    a integer,
    b integer
);


--
-- Name: float8_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.float8_tbl (
    f1 double precision
);


--
-- Name: func_index_heap; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.func_index_heap (
    f1 text,
    f2 text
);


--
-- Name: identity_dump_logged; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.identity_dump_logged (
    a integer NOT NULL
);


--
-- Name: identity_dump_logged_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.identity_dump_logged ALTER COLUMN a ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME public.identity_dump_logged_a_seq
    UNLOGGED
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: identity_dump_unlogged; Type: TABLE; Schema: public; Owner: -
--

CREATE UNLOGGED TABLE public.identity_dump_unlogged (
    a integer NOT NULL
);


--
-- Name: identity_dump_unlogged_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.identity_dump_unlogged ALTER COLUMN a ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME public.identity_dump_unlogged_a_seq
    LOGGED
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: idx_excl_part; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.idx_excl_part (
    a int4range,
    b int4range
)
PARTITION BY LIST (a);


--
-- Name: idx_excl_part_1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.idx_excl_part_1 (
    a int4range,
    b int4range
);


--
-- Name: idxpart; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.idxpart (
    a integer
)
PARTITION BY RANGE (a);


--
-- Name: idxpart1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.idxpart1 (
    a integer
);


--
-- Name: idxpart2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.idxpart2 (
    a integer
)
PARTITION BY RANGE (a);


--
-- Name: idxpart21; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.idxpart21 (
    a integer
);


--
-- Name: idxpart22; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.idxpart22 (
    a integer
);


--
-- Name: idxpart3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.idxpart3 (
    a integer
)
PARTITION BY RANGE (a);


--
-- Name: idxpart31; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.idxpart31 (
    a integer
);


--
-- Name: idxpart32; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.idxpart32 (
    a integer
);


--
-- Name: idxpart_another; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.idxpart_another (
    a integer NOT NULL,
    b integer NOT NULL
)
PARTITION BY RANGE (a);


--
-- Name: idxpart_another_1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.idxpart_another_1 (
    a integer CONSTRAINT idxpart_another_a_not_null NOT NULL,
    b integer CONSTRAINT idxpart_another_b_not_null NOT NULL
);


--
-- Name: road; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.road (
    name text,
    thepath path
);


--
-- Name: ihighway; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.ihighway (
)
INHERITS (public.road);


--
-- Name: inh_test; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.inh_test (
    a integer,
    b character(1) CONSTRAINT list_parted2_b_not_null NOT NULL
);


--
-- Name: inhf; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.inhf (
    xx text DEFAULT 'text'::text
);


--
-- Name: inhx; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.inhx (
    xx text DEFAULT 'text'::text NOT NULL,
    CONSTRAINT foo CHECK ((xx = 'text'::text))
);


--
-- Name: insert_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.insert_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: insert_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.insert_tbl (
    x integer DEFAULT nextval('public.insert_seq'::regclass),
    y text DEFAULT '-NULL-'::text,
    z integer DEFAULT ('-1'::integer * currval('public.insert_seq'::regclass)),
    CONSTRAINT insert_tbl_check CHECK (((x + z) = 0)),
    CONSTRAINT insert_tbl_con CHECK (((x >= 3) AND (y <> 'check failed'::text) AND (x < 8)))
);


--
-- Name: int2_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.int2_tbl (
    f1 smallint
);


--
-- Name: int4_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.int4_tbl (
    f1 integer
);


--
-- Name: int8_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.int8_tbl (
    q1 bigint,
    q2 bigint
);


--
-- Name: invalid_check_con; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.invalid_check_con (
    f1 integer
);


--
-- Name: invalid_check_con_child; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.invalid_check_con_child (
    CONSTRAINT inh_check_constraint CHECK ((f1 > 0))
)
INHERITS (public.invalid_check_con);


--
-- Name: itest1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest1 (
    a integer NOT NULL,
    b text
);


--
-- Name: itest10; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest10 (
    a integer NOT NULL,
    b text
);


--
-- Name: itest10_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest10 ALTER COLUMN a ADD GENERATED BY DEFAULT AS IDENTITY (
    SEQUENCE NAME public.itest10_a_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest11; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest11 (
    a integer NOT NULL,
    b text
);


--
-- Name: itest11_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest11 ALTER COLUMN a ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME public.itest11_a_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest13; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest13 (
    a integer,
    b integer NOT NULL,
    c integer NOT NULL
);


--
-- Name: itest13_b_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest13 ALTER COLUMN b ADD GENERATED BY DEFAULT AS IDENTITY (
    SEQUENCE NAME public.itest13_b_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest13_c_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest13 ALTER COLUMN c ADD GENERATED BY DEFAULT AS IDENTITY (
    SEQUENCE NAME public.itest13_c_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest14; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest14 (
    id integer NOT NULL
);


--
-- Name: itest14_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.itest14_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: itest14_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.itest14_id_seq OWNED BY public.itest14.id;


--
-- Name: itest14_id_seq1; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest14 ALTER COLUMN id ADD GENERATED BY DEFAULT AS IDENTITY (
    SEQUENCE NAME public.itest14_id_seq1
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest17; Type: TABLE; Schema: public; Owner: -
--

CREATE UNLOGGED TABLE public.itest17 (
    a integer NOT NULL,
    b text,
    c integer NOT NULL
);


--
-- Name: itest17_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest17 ALTER COLUMN a ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME public.itest17_a_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest17_c_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest17 ALTER COLUMN c ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME public.itest17_c_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest18; Type: TABLE; Schema: public; Owner: -
--

CREATE UNLOGGED TABLE public.itest18 (
    a integer NOT NULL,
    b text
);


--
-- Name: itest18_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest18 ALTER COLUMN a ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME public.itest18_a_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest1_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest1 ALTER COLUMN a ADD GENERATED BY DEFAULT AS IDENTITY (
    SEQUENCE NAME public.itest1_a_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest2 (
    a bigint NOT NULL,
    b text
);


--
-- Name: itest2_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest2 ALTER COLUMN a ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME public.itest2_a_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest3 (
    a integer NOT NULL,
    b text,
    c integer NOT NULL
);


--
-- Name: itest3_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest3 ALTER COLUMN a ADD GENERATED BY DEFAULT AS IDENTITY (
    SEQUENCE NAME public.itest3_a_seq
    START WITH 7
    INCREMENT BY 5
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest3_c_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest3 ALTER COLUMN c ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME public.itest3_c_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest4; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest4 (
    a integer,
    b text DEFAULT ''::text
);


--
-- Name: itest5; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest5 (
    a integer NOT NULL,
    b text
);


--
-- Name: itest5_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.itest5_a_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: itest5_a_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.itest5_a_seq OWNED BY public.itest5.a;


--
-- Name: itest6; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest6 (
    a integer NOT NULL,
    b text
);


--
-- Name: itest6_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest6 ALTER COLUMN a ADD GENERATED BY DEFAULT AS IDENTITY (
    SEQUENCE NAME public.itest6_a_seq
    START WITH 100
    INCREMENT BY 2
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest7; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest7 (
    a integer NOT NULL
);


--
-- Name: itest7a; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest7a (
    b text
)
INHERITS (public.itest7);


--
-- Name: itest7b; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest7b (
    a integer
);


--
-- Name: itest7c; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest7c (
    a integer NOT NULL
)
INHERITS (public.itest7b);


--
-- Name: itest7c_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest7c ALTER COLUMN a ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME public.itest7c_a_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest7d; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest7d (
    a integer NOT NULL
);


--
-- Name: itest7d_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest7d ALTER COLUMN a ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME public.itest7d_a_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: itest7e; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest7e (
)
INHERITS (public.itest7d);


--
-- Name: itest9; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.itest9 (
    a integer NOT NULL,
    b text,
    c bigint
);


--
-- Name: itest9_a_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.itest9 ALTER COLUMN a ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME public.itest9_a_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: key_dependent_view; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.key_dependent_view AS
SELECT
    NULL::integer AS key,
    NULL::character varying(20) AS data;


--
-- Name: key_dependent_view_no_cols; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.key_dependent_view_no_cols AS
SELECT;


--
-- Name: log_table; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.log_table (
    tstamp timestamp without time zone DEFAULT (timeofday())::timestamp without time zone
);


--
-- Name: main_table; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.main_table (
    a integer,
    b integer
);


--
-- Name: mvtest_tvv; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.mvtest_tvv AS
 SELECT sum(totamt) AS grandtot
   FROM public.mvtest_tv;


--
-- Name: mvtest_tvvm; Type: MATERIALIZED VIEW; Schema: public; Owner: -
--

CREATE MATERIALIZED VIEW public.mvtest_tvvm AS
 SELECT grandtot
   FROM public.mvtest_tvv
  WITH NO DATA;


--
-- Name: mvtest_tvvmv; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.mvtest_tvvmv AS
 SELECT grandtot
   FROM public.mvtest_tvvm;


--
-- Name: mvtest_bb; Type: MATERIALIZED VIEW; Schema: public; Owner: -
--

CREATE MATERIALIZED VIEW public.mvtest_bb AS
 SELECT grandtot
   FROM public.mvtest_tvvmv
  WITH NO DATA;


--
-- Name: mvtest_tm; Type: MATERIALIZED VIEW; Schema: public; Owner: -
--

CREATE MATERIALIZED VIEW public.mvtest_tm AS
 SELECT type,
    sum(amt) AS totamt
   FROM public.mvtest_t
  GROUP BY type
  WITH NO DATA;


--
-- Name: mvtest_tmm; Type: MATERIALIZED VIEW; Schema: public; Owner: -
--

CREATE MATERIALIZED VIEW public.mvtest_tmm AS
 SELECT sum(totamt) AS grandtot
   FROM public.mvtest_tm
  WITH NO DATA;


--
-- Name: mvtest_tvmm; Type: MATERIALIZED VIEW; Schema: public; Owner: -
--

CREATE MATERIALIZED VIEW public.mvtest_tvmm AS
 SELECT sum(totamt) AS grandtot
   FROM mvtest_mvschema.mvtest_tvm
  WITH NO DATA;


--
-- Name: ne_check_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.ne_check_tbl (
    x integer
);


--
-- Name: notnull_parent_upg; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_parent_upg (
    a integer
);


--
-- Name: notnull_child_upg; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_child_upg (
    CONSTRAINT nn NOT NULL a
)
INHERITS (public.notnull_parent_upg);


--
-- Name: notnull_part1_upg; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_part1_upg (
    a integer,
    b integer
)
PARTITION BY LIST (a);


--
-- Name: notnull_part1_1_upg; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_part1_1_upg (
    a integer CONSTRAINT notnull_con NOT NULL,
    b integer
);


--
-- Name: notnull_part1_2_upg; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_part1_2_upg (
    a integer CONSTRAINT nn2 NOT NULL,
    b integer
);


--
-- Name: notnull_part1_3_upg; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_part1_3_upg (
    a integer,
    b integer
);


--
-- Name: notnull_tbl1_copy; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl1_copy (
    a integer CONSTRAINT nn NOT NULL,
    b integer
);


--
-- Name: notnull_tbl1_upg; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl1_upg (
    a integer,
    b integer
);


--
-- Name: notnull_tbl3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl3 (
    a integer NOT NULL,
    b integer NOT NULL,
    CONSTRAINT notnull_tbl3_a_check CHECK ((a IS NOT NULL))
);


--
-- Name: notnull_tbl4; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl4 (
    a integer NOT NULL
);


--
-- Name: notnull_tbl4_cld; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl4_cld (
)
INHERITS (public.notnull_tbl4);


--
-- Name: notnull_tbl4_cld2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl4_cld2 (
    NOT NULL a
)
INHERITS (public.notnull_tbl4);


--
-- Name: notnull_tbl4_cld3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl4_cld3 (
    CONSTRAINT a_nn NOT NULL a
)
INHERITS (public.notnull_tbl4);


--
-- Name: notnull_tbl4_lk; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl4_lk (
    a integer CONSTRAINT notnull_tbl4_a_not_null NOT NULL
);


--
-- Name: notnull_tbl4_lk2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl4_lk2 (
    a integer CONSTRAINT notnull_tbl4_a_not_null NOT NULL
);


--
-- Name: notnull_tbl4_lk3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl4_lk3 (
    a integer CONSTRAINT a_nn NOT NULL
);


--
-- Name: notnull_tbl5; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl5 (
    a integer,
    b integer
);


--
-- Name: notnull_tbl5_child; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl5_child (
    CONSTRAINT ann NOT NULL a,
    CONSTRAINT bnn NOT NULL b
)
INHERITS (public.notnull_tbl5);


--
-- Name: notnull_tbl6; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl6 (
    a integer,
    b integer,
    CONSTRAINT notnull_tbl6_a_check CHECK ((a > 0))
)
PARTITION BY LIST (a);


--
-- Name: notnull_tbl6_1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.notnull_tbl6_1 (
    a integer CONSTRAINT ann NOT NULL,
    b integer CONSTRAINT bnn NOT NULL,
    CONSTRAINT notnull_tbl6_a_check CHECK ((a > 0))
);


--
-- Name: nummultirange_test; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.nummultirange_test (
    nmr nummultirange
);


--
-- Name: numrange_test; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.numrange_test (
    nr numrange
);


--
-- Name: nums; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.nums AS
 WITH RECURSIVE nums(n) AS (
         VALUES (1)
        UNION ALL
         SELECT (nums_1.n + 1)
           FROM nums nums_1
          WHERE (nums_1.n < 6)
        )
 SELECT n
   FROM nums;


--
-- Name: nv_parent; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.nv_parent (
    d date,
    CONSTRAINT nv_parent_check CHECK (false) NO INHERIT
);


--
-- Name: nv_child_2009; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.nv_child_2009 (
    CONSTRAINT nv_child_2009_d_check CHECK (((d >= '2009-01-01'::date) AND (d <= '2009-12-31'::date)))
)
INHERITS (public.nv_parent);


--
-- Name: nv_child_2010; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.nv_child_2010 (
)
INHERITS (public.nv_parent);


--
-- Name: nv_child_2011; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.nv_child_2011 (
    CONSTRAINT nv_child_2011_d_check CHECK (((d >= '2011-01-01'::date) AND (d <= '2011-12-31'::date)))
)
INHERITS (public.nv_parent);


--
-- Name: onek; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.onek (
    unique1 integer,
    unique2 integer,
    two integer,
    four integer,
    ten integer,
    twenty integer,
    hundred integer,
    thousand integer,
    twothousand integer,
    fivethous integer,
    tenthous integer,
    odd integer,
    even integer,
    stringu1 name,
    stringu2 name,
    string4 name
);


--
-- Name: onek2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.onek2 (
    unique1 integer,
    unique2 integer,
    two integer,
    four integer,
    ten integer,
    twenty integer,
    hundred integer,
    thousand integer,
    twothousand integer,
    fivethous integer,
    tenthous integer,
    odd integer,
    even integer,
    stringu1 name,
    stringu2 name,
    string4 name
);


--
-- Name: parted_self_fk; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.parted_self_fk (
    id bigint NOT NULL,
    id_abc bigint
)
PARTITION BY RANGE (id);


--
-- Name: part1_self_fk; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.part1_self_fk (
    id bigint NOT NULL,
    id_abc bigint
);


--
-- Name: part2_self_fk; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.part2_self_fk (
    id bigint CONSTRAINT parted_self_fk_id_not_null NOT NULL,
    id_abc bigint
);


--
-- Name: part3_self_fk; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.part3_self_fk (
    id bigint NOT NULL,
    id_abc bigint
)
PARTITION BY RANGE (id);


--
-- Name: part32_self_fk; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.part32_self_fk (
    id bigint CONSTRAINT part3_self_fk_id_not_null NOT NULL,
    id_abc bigint
);


--
-- Name: part33_self_fk; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.part33_self_fk (
    id bigint NOT NULL,
    id_abc bigint
);


--
-- Name: part_7; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.part_7 (
    a integer,
    b character(1)
)
PARTITION BY LIST (b);


--
-- Name: part_7_a_null; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.part_7_a_null (
    a integer,
    b character(1),
    CONSTRAINT check_b CHECK (((b IS NULL) OR (b = 'a'::bpchar)))
);


--
-- Name: part_rp; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.part_rp (
    a integer,
    CONSTRAINT part_rp_a_check CHECK (((a IS NOT NULL) AND (a >= 0) AND (a < 100)))
);


--
-- Name: part_rp100; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.part_rp100 (
    a integer,
    CONSTRAINT part_rp100_a_check CHECK (((a >= 123) AND (a < 133) AND (a IS NOT NULL)))
);


--
-- Name: partr_def2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.partr_def2 (
    a integer CONSTRAINT part1_a_not_null NOT NULL,
    b integer CONSTRAINT part1_b_not_null NOT NULL,
    CONSTRAINT part1_a_check CHECK ((a = 1)),
    CONSTRAINT part1_b_check CHECK (((b >= 1) AND (b <= 10)))
);


--
-- Name: perm_part_child; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.perm_part_child (
    a integer
);


--
-- Name: pitest1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.pitest1 (
    f1 date NOT NULL,
    f2 text,
    f3 bigint NOT NULL
)
PARTITION BY RANGE (f1);


--
-- Name: pitest1_f3_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.pitest1 ALTER COLUMN f3 ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME public.pitest1_f3_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: pitest1_p1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.pitest1_p1 (
    f1 date CONSTRAINT pitest1_f1_not_null NOT NULL,
    f2 text,
    f3 bigint CONSTRAINT pitest1_f3_not_null NOT NULL
);


--
-- Name: pitest1_p1_like; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.pitest1_p1_like (
    f1 date CONSTRAINT pitest1_f1_not_null NOT NULL,
    f2 text,
    f3 bigint CONSTRAINT pitest1_f3_not_null NOT NULL
);


--
-- Name: pitest1_p1_like_f3_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.pitest1_p1_like ALTER COLUMN f3 ADD GENERATED ALWAYS AS IDENTITY (
    SEQUENCE NAME public.pitest1_p1_like_f3_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: pitest1_p2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.pitest1_p2 (
    f3 bigint CONSTRAINT pitest1_f3_not_null NOT NULL,
    f2 text,
    f1 date NOT NULL
);


--
-- Name: pitest2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.pitest2 (
    f1 date NOT NULL,
    f2 text,
    f3 integer NOT NULL
)
PARTITION BY RANGE (f1);


--
-- Name: pitest2_f3_seq; Type: SEQUENCE; Schema: public; Owner: -
--

ALTER TABLE public.pitest2 ALTER COLUMN f3 ADD GENERATED BY DEFAULT AS IDENTITY (
    SEQUENCE NAME public.pitest2_f3_seq
    START WITH 1000
    INCREMENT BY 2
    NO MINVALUE
    NO MAXVALUE
    CACHE 1
);


--
-- Name: pitest2_p2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.pitest2_p2 (
    f1 date CONSTRAINT pitest2_f1_not_null NOT NULL,
    f2 text,
    f3 integer CONSTRAINT pitest2_f3_not_null NOT NULL
);


--
-- Name: point_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.point_tbl (
    f1 point
);


--
-- Name: ramp; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.ramp (
    name text,
    thepath path
);


--
-- Name: real_city; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.real_city (
    pop integer,
    cname text,
    outline path
);


--
-- Name: regress_constr_partitioned; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.regress_constr_partitioned (
    a integer
)
PARTITION BY LIST (a);


--
-- Name: regress_constr_partition1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.regress_constr_partition1 (
    a integer NOT NULL
);


--
-- Name: regress_notnull1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.regress_notnull1 (
    a integer
);


--
-- Name: regress_notnull2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.regress_notnull2 (
    NOT NULL a
)
INHERITS (public.regress_notnull1);


--
-- Name: renamecolumn; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.renamecolumn (
    d integer,
    w integer,
    x integer
);


--
-- Name: renamecolumnchild; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.renamecolumnchild (
    a integer
)
INHERITS (public.renamecolumn);


--
-- Name: renamecolumnanother; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.renamecolumnanother (
    c integer
)
INHERITS (public.renamecolumnchild);


--
-- Name: reservations; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.reservations (
    room_id integer NOT NULL,
    booked_during daterange
);


--
-- Name: rtest_admin; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_admin (
    pname text,
    sysname text
);


--
-- Name: rtest_comp; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_comp (
    part text,
    unit character(4),
    size double precision
);


--
-- Name: rtest_emp; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_emp (
    ename character(20),
    salary numeric
);


--
-- Name: rtest_emplog; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_emplog (
    ename character(20),
    who name,
    action character(10),
    newsal numeric,
    oldsal numeric
);


--
-- Name: rtest_empmass; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_empmass (
    ename character(20),
    salary numeric
);


--
-- Name: rtest_interface; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_interface (
    sysname text,
    ifname text
);


--
-- Name: rtest_nothn1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_nothn1 (
    a integer,
    b text
);


--
-- Name: rtest_nothn2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_nothn2 (
    a integer,
    b text
);


--
-- Name: rtest_nothn3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_nothn3 (
    a integer,
    b text
);


--
-- Name: rtest_nothn4; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_nothn4 (
    a integer,
    b text
);


--
-- Name: rtest_order1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_order1 (
    a integer
);


--
-- Name: rtest_order2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_order2 (
    a integer,
    b integer,
    c text
);


--
-- Name: rtest_person; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_person (
    pname text,
    pdesc text
);


--
-- Name: rtest_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.rtest_seq
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: rtest_system; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_system (
    sysname text,
    sysdesc text
);


--
-- Name: rtest_t1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_t1 (
    a integer,
    b integer
);


--
-- Name: rtest_t2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_t2 (
    a integer,
    b integer
);


--
-- Name: rtest_t3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_t3 (
    a integer,
    b integer
);


--
-- Name: rtest_t4; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_t4 (
    a integer,
    b text
);


--
-- Name: rtest_t5; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_t5 (
    a integer,
    b text
);


--
-- Name: rtest_t6; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_t6 (
    a integer,
    b text
);


--
-- Name: rtest_t7; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_t7 (
    a integer,
    b text
);


--
-- Name: rtest_t8; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_t8 (
    a integer,
    b text
);


--
-- Name: rtest_t9; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_t9 (
    a integer,
    b text
);


--
-- Name: rtest_unitfact; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_unitfact (
    unit character(4),
    factor double precision
);


--
-- Name: rtest_v1; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.rtest_v1 AS
 SELECT a,
    b
   FROM public.rtest_t1;


--
-- Name: rtest_vcomp; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.rtest_vcomp AS
 SELECT x.part,
    (x.size * y.factor) AS size_in_cm
   FROM public.rtest_comp x,
    public.rtest_unitfact y
  WHERE (x.unit = y.unit);


--
-- Name: rtest_view1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_view1 (
    a integer,
    b text,
    v boolean
);


--
-- Name: rtest_view2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_view2 (
    a integer
);


--
-- Name: rtest_view3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_view3 (
    a integer,
    b text
);


--
-- Name: rtest_view4; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rtest_view4 (
    a integer,
    b text,
    c integer
);


--
-- Name: rtest_vview1; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.rtest_vview1 AS
 SELECT a,
    b
   FROM public.rtest_view1 x
  WHERE (0 < ( SELECT count(*) AS count
           FROM public.rtest_view2 y
          WHERE (y.a = x.a)));


--
-- Name: rtest_vview2; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.rtest_vview2 AS
 SELECT a,
    b
   FROM public.rtest_view1
  WHERE v;


--
-- Name: rtest_vview3; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.rtest_vview3 AS
 SELECT a,
    b
   FROM public.rtest_vview2 x
  WHERE (0 < ( SELECT count(*) AS count
           FROM public.rtest_view2 y
          WHERE (y.a = x.a)));


--
-- Name: rtest_vview4; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.rtest_vview4 AS
 SELECT x.a,
    x.b,
    count(y.a) AS refcount
   FROM public.rtest_view1 x,
    public.rtest_view2 y
  WHERE (x.a = y.a)
  GROUP BY x.a, x.b;


--
-- Name: rtest_vview5; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.rtest_vview5 AS
 SELECT a,
    b,
    public.rtest_viewfunc1(a) AS refcount
   FROM public.rtest_view1;


--
-- Name: rule_and_refint_t1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rule_and_refint_t1 (
    id1a integer NOT NULL,
    id1b integer NOT NULL
);


--
-- Name: rule_and_refint_t2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rule_and_refint_t2 (
    id2a integer NOT NULL,
    id2c integer NOT NULL
);


--
-- Name: rule_and_refint_t3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rule_and_refint_t3 (
    id3a integer NOT NULL,
    id3b integer NOT NULL,
    id3c integer NOT NULL,
    data text
);


--
-- Name: rule_merge1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rule_merge1 (
    a integer,
    b text
);


--
-- Name: rule_merge2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rule_merge2 (
    a integer,
    b text
);


--
-- Name: rules_log; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rules_log (
    f1 integer,
    f2 integer,
    tag text,
    id integer NOT NULL
);


--
-- Name: rules_log_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.rules_log_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: rules_log_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.rules_log_id_seq OWNED BY public.rules_log.id;


--
-- Name: rules_src; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.rules_src (
    f1 integer,
    f2 integer DEFAULT 0
);


--
-- Name: ruletest_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.ruletest_tbl (
    a integer,
    b integer
);


--
-- Name: ruletest_tbl2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.ruletest_tbl2 (
    a integer,
    b integer
);


--
-- Name: sequence_test10; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sequence_test10
    AS smallint
    START WITH 1
    INCREMENT BY 1
    MINVALUE -20000
    NO MAXVALUE
    CACHE 1;


--
-- Name: sequence_test11; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sequence_test11
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sequence_test12; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sequence_test12
    AS integer
    START WITH -1
    INCREMENT BY -1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sequence_test13; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sequence_test13
    AS integer
    START WITH -32768
    INCREMENT BY 1
    MINVALUE -2147483648
    NO MAXVALUE
    CACHE 1;


--
-- Name: sequence_test14; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sequence_test14
    AS integer
    START WITH 32767
    INCREMENT BY -1
    NO MINVALUE
    MAXVALUE 2147483647
    CACHE 1;


--
-- Name: sequence_test2; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sequence_test2
    START WITH 32
    INCREMENT BY 4
    MINVALUE 5
    MAXVALUE 36
    CACHE 1
    CYCLE;


--
-- Name: sequence_test3; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sequence_test3
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sequence_test4; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sequence_test4
    START WITH -1
    INCREMENT BY -1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sequence_test5; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sequence_test5
    AS smallint
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sequence_test6; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sequence_test6
    AS smallint
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sequence_test7; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sequence_test7
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sequence_test8; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sequence_test8
    AS smallint
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    MAXVALUE 20000
    CACHE 1;


--
-- Name: sequence_test9; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sequence_test9
    AS smallint
    START WITH -1
    INCREMENT BY -1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: shighway; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.shighway (
    surface text
)
INHERITS (public.road);


--
-- Name: shoe_data; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.shoe_data (
    shoename character(10),
    sh_avail integer,
    slcolor character(10),
    slminlen double precision,
    slmaxlen double precision,
    slunit character(8)
);


--
-- Name: unit; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.unit (
    un_name character(8),
    un_fact double precision
);


--
-- Name: shoe; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.shoe AS
 SELECT sh.shoename,
    sh.sh_avail,
    sh.slcolor,
    sh.slminlen,
    (sh.slminlen * un.un_fact) AS slminlen_cm,
    sh.slmaxlen,
    (sh.slmaxlen * un.un_fact) AS slmaxlen_cm,
    sh.slunit
   FROM public.shoe_data sh,
    public.unit un
  WHERE (sh.slunit = un.un_name);


--
-- Name: shoelace_data; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.shoelace_data (
    sl_name character(10),
    sl_avail integer,
    sl_color character(10),
    sl_len double precision,
    sl_unit character(8)
);


--
-- Name: shoelace; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.shoelace AS
 SELECT s.sl_name,
    s.sl_avail,
    s.sl_color,
    s.sl_len,
    s.sl_unit,
    (s.sl_len * u.un_fact) AS sl_len_cm
   FROM public.shoelace_data s,
    public.unit u
  WHERE (s.sl_unit = u.un_name);


--
-- Name: shoe_ready; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.shoe_ready AS
 SELECT rsh.shoename,
    rsh.sh_avail,
    rsl.sl_name,
    rsl.sl_avail,
    int4smaller(rsh.sh_avail, rsl.sl_avail) AS total_avail
   FROM public.shoe rsh,
    public.shoelace rsl
  WHERE ((rsl.sl_color = rsh.slcolor) AND (rsl.sl_len_cm >= rsh.slminlen_cm) AND (rsl.sl_len_cm <= rsh.slmaxlen_cm));


--
-- Name: shoelace_arrive; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.shoelace_arrive (
    arr_name character(10),
    arr_quant integer
);


--
-- Name: shoelace_obsolete; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.shoelace_obsolete AS
 SELECT sl_name,
    sl_avail,
    sl_color,
    sl_len,
    sl_unit,
    sl_len_cm
   FROM public.shoelace
  WHERE (NOT (EXISTS ( SELECT shoe.shoename
           FROM public.shoe
          WHERE (shoe.slcolor = shoelace.sl_color))));


--
-- Name: shoelace_candelete; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.shoelace_candelete AS
 SELECT sl_name,
    sl_avail,
    sl_color,
    sl_len,
    sl_unit,
    sl_len_cm
   FROM public.shoelace_obsolete
  WHERE (sl_avail = 0);


--
-- Name: shoelace_log; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.shoelace_log (
    sl_name character(10),
    sl_avail integer,
    log_who name,
    log_when timestamp without time zone
);


--
-- Name: shoelace_ok; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.shoelace_ok (
    ok_name character(10),
    ok_quant integer
);


--
-- Name: sj; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sj (
    a integer,
    b integer,
    c integer
);


--
-- Name: sj_t1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sj_t1 (
    id integer NOT NULL,
    a integer
);


--
-- Name: sj_t1_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sj_t1_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sj_t1_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.sj_t1_id_seq OWNED BY public.sj_t1.id;


--
-- Name: sj_t2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sj_t2 (
    id integer NOT NULL,
    a integer
);


--
-- Name: sj_t2_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sj_t2_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sj_t2_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.sj_t2_id_seq OWNED BY public.sj_t2.id;


--
-- Name: sj_t3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sj_t3 (
    id integer NOT NULL,
    a integer
);


--
-- Name: sj_t3_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sj_t3_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sj_t3_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.sj_t3_id_seq OWNED BY public.sj_t3.id;


--
-- Name: sj_t4; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sj_t4 (
    id integer NOT NULL,
    a integer
);


--
-- Name: sj_t4_id_seq; Type: SEQUENCE; Schema: public; Owner: -
--

CREATE SEQUENCE public.sj_t4_id_seq
    AS integer
    START WITH 1
    INCREMENT BY 1
    NO MINVALUE
    NO MAXVALUE
    CACHE 1;


--
-- Name: sj_t4_id_seq; Type: SEQUENCE OWNED BY; Schema: public; Owner: -
--

ALTER SEQUENCE public.sj_t4_id_seq OWNED BY public.sj_t4.id;


--
-- Name: sk; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sk (
    a integer,
    b integer
);


--
-- Name: skip_wal_skip_rewrite_index; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.skip_wal_skip_rewrite_index (
    c character varying(20) NOT NULL
);


--
-- Name: sl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.sl (
    a integer,
    b integer,
    c integer,
    bool_col boolean
);


--
-- Name: slow_emp4000; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.slow_emp4000 (
    home_base box
);


--
-- Name: street; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.street AS
 SELECT r.name,
    r.thepath,
    c.cname
   FROM ONLY public.road r,
    public.real_city c
  WHERE (c.outline ?# r.thepath);


--
-- Name: student; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.student (
    gpa double precision
)
INHERITS (public.person);


--
-- Name: stud_emp; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.stud_emp (
    percent integer
)
INHERITS (public.emp, public.student);


--
-- Name: sums_1_100; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.sums_1_100 AS
 WITH RECURSIVE t(n) AS (
         VALUES (1)
        UNION ALL
         SELECT (t_1.n + 1)
           FROM t t_1
          WHERE (t_1.n < 100)
        )
 SELECT sum(n) AS sum
   FROM t;


--
-- Name: target_parted; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.target_parted (
    a integer,
    b integer
)
PARTITION BY LIST (a);


--
-- Name: tenk1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tenk1 (
    unique1 integer,
    unique2 integer,
    two integer,
    four integer,
    ten integer,
    twenty integer,
    hundred integer,
    thousand integer,
    twothousand integer,
    fivethous integer,
    tenthous integer,
    odd integer,
    even integer,
    stringu1 name,
    stringu2 name,
    string4 name
);


--
-- Name: tenk2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tenk2 (
    unique1 integer,
    unique2 integer,
    two integer,
    four integer,
    ten integer,
    twenty integer,
    hundred integer,
    thousand integer,
    twothousand integer,
    fivethous integer,
    tenthous integer,
    odd integer,
    even integer,
    stringu1 name,
    stringu2 name,
    string4 name
);


--
-- Name: test_inh_check; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_inh_check (
    a numeric,
    b numeric,
    CONSTRAINT bmerged CHECK (((b)::double precision > (1)::double precision)),
    CONSTRAINT bnoinherit CHECK (((b)::double precision > (100)::double precision)) NO INHERIT,
    CONSTRAINT test_inh_check_a_check CHECK (((a)::double precision > (10.2)::double precision))
);


--
-- Name: test_inh_check_child; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_inh_check_child (
    CONSTRAINT blocal CHECK (((b)::double precision < (1000)::double precision)),
    CONSTRAINT bmerged CHECK (((b)::double precision > (1)::double precision))
)
INHERITS (public.test_inh_check);


--
-- Name: test_range_excl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_range_excl (
    room int4range,
    speaker int4range,
    during tsrange
);


--
-- Name: test_range_gist; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_range_gist (
    ir int4range
);


--
-- Name: test_range_spgist; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_range_spgist (
    ir int4range
);


--
-- Name: test_storage; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_storage (
    a text,
    c text,
    b integer DEFAULT (random())::integer
);
ALTER TABLE ONLY public.test_storage ALTER COLUMN a SET STORAGE EXTERNAL;
ALTER TABLE ONLY public.test_storage ALTER COLUMN c SET STORAGE PLAIN;


--
-- Name: test_tbl3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_tbl3 (
    c public.test_type3
);


--
-- Name: test_type_diff; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_type_diff (
    f1 integer,
    f2 bigint
);


--
-- Name: test_type_diff2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_type_diff2 (
    int_two smallint,
    int_four bigint,
    int_eight bigint
);


--
-- Name: test_type_diff2_c1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_type_diff2_c1 (
    int_two smallint,
    int_four bigint,
    int_eight bigint
)
INHERITS (public.test_type_diff2);


--
-- Name: test_type_diff2_c2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_type_diff2_c2 (
    int_two smallint,
    int_four bigint,
    int_eight bigint
)
INHERITS (public.test_type_diff2);


--
-- Name: test_type_diff2_c3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_type_diff2_c3 (
    int_two smallint,
    int_four bigint,
    int_eight bigint
)
INHERITS (public.test_type_diff2);


--
-- Name: test_type_diff_c; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.test_type_diff_c (
    extra smallint
)
INHERITS (public.test_type_diff);


--
-- Name: text_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.text_tbl (
    f1 text
);


--
-- Name: textrange_test; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.textrange_test (
    tr public.textrange
);


--
-- Name: thethings; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.thethings (
    stuff public.things
);


--
-- Name: toyemp; Type: VIEW; Schema: public; Owner: -
--

CREATE VIEW public.toyemp AS
 SELECT name,
    age,
    location,
    (12 * salary) AS annualsal
   FROM public.emp;


--
-- Name: trigger_parted; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.trigger_parted (
    a integer NOT NULL
)
PARTITION BY LIST (a);


--
-- Name: trigger_parted_p1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.trigger_parted_p1 (
    a integer CONSTRAINT trigger_parted_a_not_null NOT NULL
)
PARTITION BY LIST (a);


--
-- Name: trigger_parted_p1_1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.trigger_parted_p1_1 (
    a integer CONSTRAINT trigger_parted_a_not_null NOT NULL
);


--
-- Name: trigger_parted_p2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.trigger_parted_p2 (
    a integer CONSTRAINT trigger_parted_a_not_null NOT NULL
)
PARTITION BY LIST (a);


--
-- Name: trigger_parted_p2_2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.trigger_parted_p2_2 (
    a integer CONSTRAINT trigger_parted_a_not_null NOT NULL
);


--
-- Name: tt0; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tt0 OF public.tt_t0 (
    x NOT NULL
);


--
-- Name: tt1; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tt1 (
    x integer,
    y bigint
);


--
-- Name: tt2; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tt2 (
    x integer,
    y numeric(9,2)
);


--
-- Name: tt3; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tt3 (
    y numeric(8,2),
    x integer
);


--
-- Name: tt4; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tt4 (
    x integer
);


--
-- Name: tt5; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tt5 (
    x integer,
    y numeric(8,2),
    z integer
);


--
-- Name: tt6; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tt6 (
)
INHERITS (public.tt0);


--
-- Name: tt7; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.tt7 (
    x integer,
    y numeric(8,2)
);


--
-- Name: varchar_tbl; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.varchar_tbl (
    f1 character varying(4)
);


--
-- Name: view_base_table; Type: TABLE; Schema: public; Owner: -
--

CREATE TABLE public.view_base_table (
    key integer NOT NULL,
    data character varying(20)
);


--
-- Name: pk; Type: TABLE; Schema: regress_indexing; Owner: -
--

CREATE TABLE regress_indexing.pk (
    a integer NOT NULL
)
PARTITION BY RANGE (a);


--
-- Name: pk1; Type: TABLE; Schema: regress_indexing; Owner: -
--

CREATE TABLE regress_indexing.pk1 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
);


--
-- Name: pk2; Type: TABLE; Schema: regress_indexing; Owner: -
--

CREATE TABLE regress_indexing.pk2 (
    a integer NOT NULL
);


--
-- Name: pk3; Type: TABLE; Schema: regress_indexing; Owner: -
--

CREATE TABLE regress_indexing.pk3 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
);


--
-- Name: pk4; Type: TABLE; Schema: regress_indexing; Owner: -
--

CREATE TABLE regress_indexing.pk4 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
);


--
-- Name: pk5; Type: TABLE; Schema: regress_indexing; Owner: -
--

CREATE TABLE regress_indexing.pk5 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
)
PARTITION BY RANGE (a);


--
-- Name: pk51; Type: TABLE; Schema: regress_indexing; Owner: -
--

CREATE TABLE regress_indexing.pk51 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
);


--
-- Name: pk52; Type: TABLE; Schema: regress_indexing; Owner: -
--

CREATE TABLE regress_indexing.pk52 (
    a integer CONSTRAINT pk_a_not_null NOT NULL
);


--
-- Name: rls_tbl; Type: TABLE; Schema: regress_rls_schema; Owner: -
--

CREATE TABLE regress_rls_schema.rls_tbl (
    c1 integer
);


--
-- Name: rls_tbl_force; Type: TABLE; Schema: regress_rls_schema; Owner: -
--

CREATE TABLE regress_rls_schema.rls_tbl_force (
    c1 integer
);

ALTER TABLE ONLY regress_rls_schema.rls_tbl_force FORCE ROW LEVEL SECURITY;


--
-- Name: fk1; Type: TABLE ATTACH; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.fk ATTACH PARTITION fkpart3.fk1 FOR VALUES FROM (0) TO (750);


--
-- Name: fk2; Type: TABLE ATTACH; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.fk ATTACH PARTITION fkpart3.fk2 FOR VALUES FROM (750) TO (3500);


--
-- Name: fk3; Type: TABLE ATTACH; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.fk ATTACH PARTITION fkpart3.fk3 FOR VALUES FROM (3500) TO (5000);


--
-- Name: pk1; Type: TABLE ATTACH; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk ATTACH PARTITION fkpart3.pk1 FOR VALUES FROM (0) TO (1000);


--
-- Name: pk2; Type: TABLE ATTACH; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk ATTACH PARTITION fkpart3.pk2 FOR VALUES FROM (1000) TO (2000);


--
-- Name: pk3; Type: TABLE ATTACH; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk ATTACH PARTITION fkpart3.pk3 FOR VALUES FROM (2000) TO (3000);


--
-- Name: pk4; Type: TABLE ATTACH; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk ATTACH PARTITION fkpart3.pk4 FOR VALUES FROM (3000) TO (4000);


--
-- Name: pk5; Type: TABLE ATTACH; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk ATTACH PARTITION fkpart3.pk5 FOR VALUES FROM (4000) TO (5000);


--
-- Name: pk51; Type: TABLE ATTACH; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk5 ATTACH PARTITION fkpart3.pk51 FOR VALUES FROM (4000) TO (4500);


--
-- Name: pk52; Type: TABLE ATTACH; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk5 ATTACH PARTITION fkpart3.pk52 FOR VALUES FROM (4500) TO (5000);


--
-- Name: droppk1; Type: TABLE ATTACH; Schema: fkpart4; Owner: -
--

ALTER TABLE ONLY fkpart4.droppk ATTACH PARTITION fkpart4.droppk1 FOR VALUES FROM (0) TO (1000);


--
-- Name: droppk2; Type: TABLE ATTACH; Schema: fkpart4; Owner: -
--

ALTER TABLE ONLY fkpart4.droppk ATTACH PARTITION fkpart4.droppk2 FOR VALUES FROM (1000) TO (2000);


--
-- Name: droppk2_d; Type: TABLE ATTACH; Schema: fkpart4; Owner: -
--

ALTER TABLE ONLY fkpart4.droppk2 ATTACH PARTITION fkpart4.droppk2_d DEFAULT;


--
-- Name: droppk_d; Type: TABLE ATTACH; Schema: fkpart4; Owner: -
--

ALTER TABLE ONLY fkpart4.droppk ATTACH PARTITION fkpart4.droppk_d DEFAULT;


--
-- Name: fk1; Type: TABLE ATTACH; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.fk ATTACH PARTITION fkpart5.fk1 FOR VALUES IN (1);


--
-- Name: fk11; Type: TABLE ATTACH; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.fk1 ATTACH PARTITION fkpart5.fk11 FOR VALUES IN (1);


--
-- Name: fk2; Type: TABLE ATTACH; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.fk ATTACH PARTITION fkpart5.fk2 FOR VALUES IN (2);


--
-- Name: fk3; Type: TABLE ATTACH; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.fk ATTACH PARTITION fkpart5.fk3 FOR VALUES IN (3);


--
-- Name: pk1; Type: TABLE ATTACH; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.pk ATTACH PARTITION fkpart5.pk1 FOR VALUES IN (1);


--
-- Name: pk11; Type: TABLE ATTACH; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.pk1 ATTACH PARTITION fkpart5.pk11 FOR VALUES IN (1);


--
-- Name: pk2; Type: TABLE ATTACH; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.pk ATTACH PARTITION fkpart5.pk2 FOR VALUES IN (2);


--
-- Name: pk3; Type: TABLE ATTACH; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.pk ATTACH PARTITION fkpart5.pk3 FOR VALUES IN (31, 32);


--
-- Name: pk31; Type: TABLE ATTACH; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.pk3 ATTACH PARTITION fkpart5.pk31 FOR VALUES IN (31);


--
-- Name: pk32; Type: TABLE ATTACH; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.pk3 ATTACH PARTITION fkpart5.pk32 FOR VALUES IN (32);


--
-- Name: pk1; Type: TABLE ATTACH; Schema: fkpart6; Owner: -
--

ALTER TABLE ONLY fkpart6.pk ATTACH PARTITION fkpart6.pk1 FOR VALUES FROM (1) TO (100);


--
-- Name: pk11; Type: TABLE ATTACH; Schema: fkpart6; Owner: -
--

ALTER TABLE ONLY fkpart6.pk1 ATTACH PARTITION fkpart6.pk11 FOR VALUES FROM (1) TO (50);


--
-- Name: pk12; Type: TABLE ATTACH; Schema: fkpart6; Owner: -
--

ALTER TABLE ONLY fkpart6.pk1 ATTACH PARTITION fkpart6.pk12 FOR VALUES FROM (50) TO (100);


--
-- Name: gtest_child; Type: TABLE ATTACH; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest_parent ATTACH PARTITION generated_stored_tests.gtest_child FOR VALUES FROM ('2016-07-01') TO ('2016-08-01');


--
-- Name: gtest_child2; Type: TABLE ATTACH; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest_parent ATTACH PARTITION generated_stored_tests.gtest_child2 FOR VALUES FROM ('2016-08-01') TO ('2016-09-01');


--
-- Name: gtest_child3; Type: TABLE ATTACH; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest_parent ATTACH PARTITION generated_stored_tests.gtest_child3 FOR VALUES FROM ('2016-09-01') TO ('2016-10-01');


--
-- Name: gtest_child; Type: TABLE ATTACH; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest_parent ATTACH PARTITION generated_virtual_tests.gtest_child FOR VALUES FROM ('2016-07-01') TO ('2016-08-01');


--
-- Name: gtest_child2; Type: TABLE ATTACH; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest_parent ATTACH PARTITION generated_virtual_tests.gtest_child2 FOR VALUES FROM ('2016-08-01') TO ('2016-09-01');


--
-- Name: gtest_child3; Type: TABLE ATTACH; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest_parent ATTACH PARTITION generated_virtual_tests.gtest_child3 FOR VALUES FROM ('2016-09-01') TO ('2016-10-01');


--
-- Name: gtestnn_child; Type: TABLE ATTACH; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtestnn_parent ATTACH PARTITION generated_virtual_tests.gtestnn_child FOR VALUES FROM (1) TO (5);


--
-- Name: gtestnn_childdef; Type: TABLE ATTACH; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtestnn_parent ATTACH PARTITION generated_virtual_tests.gtestnn_childdef DEFAULT;


--
-- Name: atnnpart1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.atnnparted ATTACH PARTITION public.atnnpart1 FOR VALUES IN (1);


--
-- Name: attach_parted_part1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.attach_parted ATTACH PARTITION public.attach_parted_part1 FOR VALUES IN (1);


--
-- Name: bar2; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.bar1 ATTACH PARTITION public.bar2 DEFAULT;


--
-- Name: covidxpart1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.covidxpart ATTACH PARTITION public.covidxpart1 FOR VALUES IN (1);


--
-- Name: covidxpart2; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.covidxpart ATTACH PARTITION public.covidxpart2 FOR VALUES IN (2);


--
-- Name: covidxpart3; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.covidxpart ATTACH PARTITION public.covidxpart3 FOR VALUES IN (3);


--
-- Name: covidxpart4; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.covidxpart ATTACH PARTITION public.covidxpart4 FOR VALUES IN (4);


--
-- Name: fk_partitioned_fk_1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_partitioned_fk ATTACH PARTITION public.fk_partitioned_fk_1 FOR VALUES IN (NULL, 500, 501, 502);


--
-- Name: fk_partitioned_fk_2; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_partitioned_fk ATTACH PARTITION public.fk_partitioned_fk_2 FOR VALUES IN (1600);


--
-- Name: fk_partitioned_fk_2_1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_partitioned_fk_2 ATTACH PARTITION public.fk_partitioned_fk_2_1 FOR VALUES FROM (0) TO (1000);


--
-- Name: fk_partitioned_fk_2_2; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_partitioned_fk_2 ATTACH PARTITION public.fk_partitioned_fk_2_2 FOR VALUES FROM (1000) TO (2000);


--
-- Name: fk_partitioned_fk_3; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_partitioned_fk ATTACH PARTITION public.fk_partitioned_fk_3 FOR VALUES IN (2500, 2501, 2502, 2503);


--
-- Name: fk_partitioned_fk_4; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_partitioned_fk ATTACH PARTITION public.fk_partitioned_fk_4 FOR VALUES IN (3500, 3502);


--
-- Name: fk_partitioned_fk_4_1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_partitioned_fk_4 ATTACH PARTITION public.fk_partitioned_fk_4_1 FOR VALUES FROM (1, 1) TO (100, 100);


--
-- Name: fk_partitioned_fk_4_2; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_partitioned_fk_4 ATTACH PARTITION public.fk_partitioned_fk_4_2 FOR VALUES FROM (100, 100) TO (1000, 1000);


--
-- Name: fk_partitioned_fk_5; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_partitioned_fk ATTACH PARTITION public.fk_partitioned_fk_5 FOR VALUES IN (4500);


--
-- Name: fk_partitioned_fk_5_1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_partitioned_fk_5 ATTACH PARTITION public.fk_partitioned_fk_5_1 FOR VALUES FROM (0) TO (10);


--
-- Name: idx_excl_part_1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.idx_excl_part ATTACH PARTITION public.idx_excl_part_1 FOR VALUES IN ('[0,1)');


--
-- Name: idxpart1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.idxpart ATTACH PARTITION public.idxpart1 FOR VALUES FROM (0) TO (100);


--
-- Name: idxpart2; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.idxpart ATTACH PARTITION public.idxpart2 FOR VALUES FROM (100) TO (1000);


--
-- Name: idxpart21; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.idxpart2 ATTACH PARTITION public.idxpart21 FOR VALUES FROM (100) TO (200);


--
-- Name: idxpart22; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.idxpart2 ATTACH PARTITION public.idxpart22 FOR VALUES FROM (200) TO (300);


--
-- Name: idxpart3; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.idxpart ATTACH PARTITION public.idxpart3 FOR VALUES FROM (1000) TO (2000);


--
-- Name: idxpart31; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.idxpart3 ATTACH PARTITION public.idxpart31 FOR VALUES FROM (1000) TO (1200);


--
-- Name: idxpart32; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.idxpart3 ATTACH PARTITION public.idxpart32 FOR VALUES FROM (1200) TO (1400);


--
-- Name: idxpart_another_1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.idxpart_another ATTACH PARTITION public.idxpart_another_1 FOR VALUES FROM (0) TO (100);


--
-- Name: notnull_part1_1_upg; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notnull_part1_upg ATTACH PARTITION public.notnull_part1_1_upg FOR VALUES IN (1, 2);


--
-- Name: notnull_part1_2_upg; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notnull_part1_upg ATTACH PARTITION public.notnull_part1_2_upg FOR VALUES IN (3, 4);


--
-- Name: notnull_part1_3_upg; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notnull_part1_upg ATTACH PARTITION public.notnull_part1_3_upg FOR VALUES IN (NULL, 5);


--
-- Name: notnull_tbl6_1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notnull_tbl6 ATTACH PARTITION public.notnull_tbl6_1 FOR VALUES IN (1);


--
-- Name: part1_self_fk; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.parted_self_fk ATTACH PARTITION public.part1_self_fk FOR VALUES FROM ('0') TO ('10');


--
-- Name: part2_self_fk; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.parted_self_fk ATTACH PARTITION public.part2_self_fk FOR VALUES FROM ('10') TO ('20');


--
-- Name: part32_self_fk; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.part3_self_fk ATTACH PARTITION public.part32_self_fk FOR VALUES FROM ('20') TO ('30');


--
-- Name: part33_self_fk; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.part3_self_fk ATTACH PARTITION public.part33_self_fk FOR VALUES FROM ('30') TO ('40');


--
-- Name: part3_self_fk; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.parted_self_fk ATTACH PARTITION public.part3_self_fk FOR VALUES FROM ('30') TO ('40');


--
-- Name: part_7_a_null; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.part_7 ATTACH PARTITION public.part_7_a_null FOR VALUES IN ('a', NULL);


--
-- Name: pitest1_p1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pitest1 ATTACH PARTITION public.pitest1_p1 FOR VALUES FROM ('2016-07-01') TO ('2016-08-01');


--
-- Name: pitest1_p2; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pitest1 ATTACH PARTITION public.pitest1_p2 FOR VALUES FROM ('2016-08-01') TO ('2016-09-01');


--
-- Name: pitest2_p2; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pitest2 ATTACH PARTITION public.pitest2_p2 FOR VALUES FROM ('2016-08-01') TO ('2016-09-01');


--
-- Name: regress_constr_partition1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.regress_constr_partitioned ATTACH PARTITION public.regress_constr_partition1 FOR VALUES IN (1);


--
-- Name: trigger_parted_p1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.trigger_parted ATTACH PARTITION public.trigger_parted_p1 FOR VALUES IN (1);


--
-- Name: trigger_parted_p1_1; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.trigger_parted_p1 ATTACH PARTITION public.trigger_parted_p1_1 FOR VALUES IN (1);


--
-- Name: trigger_parted_p2; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.trigger_parted ATTACH PARTITION public.trigger_parted_p2 FOR VALUES IN (2);


--
-- Name: trigger_parted_p2_2; Type: TABLE ATTACH; Schema: public; Owner: -
--

ALTER TABLE ONLY public.trigger_parted_p2 ATTACH PARTITION public.trigger_parted_p2_2 FOR VALUES IN (2);


--
-- Name: pk1; Type: TABLE ATTACH; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk ATTACH PARTITION regress_indexing.pk1 FOR VALUES FROM (0) TO (1000);


--
-- Name: pk2; Type: TABLE ATTACH; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk ATTACH PARTITION regress_indexing.pk2 FOR VALUES FROM (1000) TO (2000);


--
-- Name: pk3; Type: TABLE ATTACH; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk ATTACH PARTITION regress_indexing.pk3 FOR VALUES FROM (2000) TO (3000);


--
-- Name: pk4; Type: TABLE ATTACH; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk ATTACH PARTITION regress_indexing.pk4 FOR VALUES FROM (3000) TO (4000);


--
-- Name: pk5; Type: TABLE ATTACH; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk ATTACH PARTITION regress_indexing.pk5 FOR VALUES FROM (4000) TO (5000);


--
-- Name: pk51; Type: TABLE ATTACH; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk5 ATTACH PARTITION regress_indexing.pk51 FOR VALUES FROM (4000) TO (4500);


--
-- Name: pk52; Type: TABLE ATTACH; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk5 ATTACH PARTITION regress_indexing.pk52 FOR VALUES FROM (4500) TO (5000);


--
-- Name: emp1 id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.emp1 ALTER COLUMN id SET DEFAULT nextval('public.emp1_id_seq'::regclass);


--
-- Name: itest5 a; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.itest5 ALTER COLUMN a SET DEFAULT nextval('public.itest5_a_seq'::regclass);


--
-- Name: rules_log id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.rules_log ALTER COLUMN id SET DEFAULT nextval('public.rules_log_id_seq'::regclass);


--
-- Name: sj_t1 id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sj_t1 ALTER COLUMN id SET DEFAULT nextval('public.sj_t1_id_seq'::regclass);


--
-- Name: sj_t2 id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sj_t2 ALTER COLUMN id SET DEFAULT nextval('public.sj_t2_id_seq'::regclass);


--
-- Name: sj_t3 id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sj_t3 ALTER COLUMN id SET DEFAULT nextval('public.sj_t3_id_seq'::regclass);


--
-- Name: sj_t4 id; Type: DEFAULT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sj_t4 ALTER COLUMN id SET DEFAULT nextval('public.sj_t4_id_seq'::regclass);


--
-- Name: pk pk_pkey; Type: CONSTRAINT; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk
    ADD CONSTRAINT pk_pkey PRIMARY KEY (a);


--
-- Name: pk1 pk1_pkey; Type: CONSTRAINT; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk1
    ADD CONSTRAINT pk1_pkey PRIMARY KEY (a);


--
-- Name: pk2 pk2_pkey; Type: CONSTRAINT; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk2
    ADD CONSTRAINT pk2_pkey PRIMARY KEY (a);


--
-- Name: pk3 pk3_pkey; Type: CONSTRAINT; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk3
    ADD CONSTRAINT pk3_pkey PRIMARY KEY (a);


--
-- Name: pk4 pk4_pkey; Type: CONSTRAINT; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk4
    ADD CONSTRAINT pk4_pkey PRIMARY KEY (a);


--
-- Name: pk5 pk5_pkey; Type: CONSTRAINT; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk5
    ADD CONSTRAINT pk5_pkey PRIMARY KEY (a);


--
-- Name: pk51 pk51_pkey; Type: CONSTRAINT; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk51
    ADD CONSTRAINT pk51_pkey PRIMARY KEY (a);


--
-- Name: pk52 pk52_pkey; Type: CONSTRAINT; Schema: fkpart3; Owner: -
--

ALTER TABLE ONLY fkpart3.pk52
    ADD CONSTRAINT pk52_pkey PRIMARY KEY (a);


--
-- Name: droppk droppk_pkey; Type: CONSTRAINT; Schema: fkpart4; Owner: -
--

ALTER TABLE ONLY fkpart4.droppk
    ADD CONSTRAINT droppk_pkey PRIMARY KEY (a);


--
-- Name: droppk1 droppk1_pkey; Type: CONSTRAINT; Schema: fkpart4; Owner: -
--

ALTER TABLE ONLY fkpart4.droppk1
    ADD CONSTRAINT droppk1_pkey PRIMARY KEY (a);


--
-- Name: droppk21 droppk21_pkey; Type: CONSTRAINT; Schema: fkpart4; Owner: -
--

ALTER TABLE ONLY fkpart4.droppk21
    ADD CONSTRAINT droppk21_pkey PRIMARY KEY (a);


--
-- Name: droppk2 droppk2_pkey; Type: CONSTRAINT; Schema: fkpart4; Owner: -
--

ALTER TABLE ONLY fkpart4.droppk2
    ADD CONSTRAINT droppk2_pkey PRIMARY KEY (a);


--
-- Name: droppk2_d droppk2_d_pkey; Type: CONSTRAINT; Schema: fkpart4; Owner: -
--

ALTER TABLE ONLY fkpart4.droppk2_d
    ADD CONSTRAINT droppk2_d_pkey PRIMARY KEY (a);


--
-- Name: droppk_d droppk_d_pkey; Type: CONSTRAINT; Schema: fkpart4; Owner: -
--

ALTER TABLE ONLY fkpart4.droppk_d
    ADD CONSTRAINT droppk_d_pkey PRIMARY KEY (a);


--
-- Name: pk pk_pkey; Type: CONSTRAINT; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.pk
    ADD CONSTRAINT pk_pkey PRIMARY KEY (a);


--
-- Name: pk1 pk1_pkey; Type: CONSTRAINT; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.pk1
    ADD CONSTRAINT pk1_pkey PRIMARY KEY (a);


--
-- Name: pk11 pk11_pkey; Type: CONSTRAINT; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.pk11
    ADD CONSTRAINT pk11_pkey PRIMARY KEY (a);


--
-- Name: pk2 pk2_pkey; Type: CONSTRAINT; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.pk2
    ADD CONSTRAINT pk2_pkey PRIMARY KEY (a);


--
-- Name: pk3 pk3_pkey; Type: CONSTRAINT; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.pk3
    ADD CONSTRAINT pk3_pkey PRIMARY KEY (a);


--
-- Name: pk31 pk31_pkey; Type: CONSTRAINT; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.pk31
    ADD CONSTRAINT pk31_pkey PRIMARY KEY (a);


--
-- Name: pk32 pk32_pkey; Type: CONSTRAINT; Schema: fkpart5; Owner: -
--

ALTER TABLE ONLY fkpart5.pk32
    ADD CONSTRAINT pk32_pkey PRIMARY KEY (a);


--
-- Name: pk pk_pkey; Type: CONSTRAINT; Schema: fkpart6; Owner: -
--

ALTER TABLE ONLY fkpart6.pk
    ADD CONSTRAINT pk_pkey PRIMARY KEY (a);


--
-- Name: pk1 pk1_pkey; Type: CONSTRAINT; Schema: fkpart6; Owner: -
--

ALTER TABLE ONLY fkpart6.pk1
    ADD CONSTRAINT pk1_pkey PRIMARY KEY (a);


--
-- Name: pk11 pk11_pkey; Type: CONSTRAINT; Schema: fkpart6; Owner: -
--

ALTER TABLE ONLY fkpart6.pk11
    ADD CONSTRAINT pk11_pkey PRIMARY KEY (a);


--
-- Name: pk12 pk12_pkey; Type: CONSTRAINT; Schema: fkpart6; Owner: -
--

ALTER TABLE ONLY fkpart6.pk12
    ADD CONSTRAINT pk12_pkey PRIMARY KEY (a);


--
-- Name: gtest20b chk; Type: CHECK CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE generated_stored_tests.gtest20b
    ADD CONSTRAINT chk CHECK ((b < 50)) NOT VALID;


--
-- Name: gtest0 gtest0_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest0
    ADD CONSTRAINT gtest0_pkey PRIMARY KEY (a);


--
-- Name: gtest10 gtest10_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest10
    ADD CONSTRAINT gtest10_pkey PRIMARY KEY (a);


--
-- Name: gtest10a gtest10a_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest10a
    ADD CONSTRAINT gtest10a_pkey PRIMARY KEY (a);


--
-- Name: gtest1 gtest1_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest1
    ADD CONSTRAINT gtest1_pkey PRIMARY KEY (a);


--
-- Name: gtest20 gtest20_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest20
    ADD CONSTRAINT gtest20_pkey PRIMARY KEY (a);


--
-- Name: gtest20a gtest20a_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest20a
    ADD CONSTRAINT gtest20a_pkey PRIMARY KEY (a);


--
-- Name: gtest20b gtest20b_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest20b
    ADD CONSTRAINT gtest20b_pkey PRIMARY KEY (a);


--
-- Name: gtest21a gtest21a_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest21a
    ADD CONSTRAINT gtest21a_pkey PRIMARY KEY (a);


--
-- Name: gtest21b gtest21b_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest21b
    ADD CONSTRAINT gtest21b_pkey PRIMARY KEY (a);


--
-- Name: gtest22a gtest22a_b_key; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest22a
    ADD CONSTRAINT gtest22a_b_key UNIQUE (b);


--
-- Name: gtest22a gtest22a_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest22a
    ADD CONSTRAINT gtest22a_pkey PRIMARY KEY (a);


--
-- Name: gtest22b gtest22b_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest22b
    ADD CONSTRAINT gtest22b_pkey PRIMARY KEY (a, b);


--
-- Name: gtest23p gtest23p_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest23p
    ADD CONSTRAINT gtest23p_pkey PRIMARY KEY (y);


--
-- Name: gtest23q gtest23q_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest23q
    ADD CONSTRAINT gtest23q_pkey PRIMARY KEY (a);


--
-- Name: gtest24 gtest24_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest24
    ADD CONSTRAINT gtest24_pkey PRIMARY KEY (a);


--
-- Name: gtest24r gtest24r_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest24r
    ADD CONSTRAINT gtest24r_pkey PRIMARY KEY (a);


--
-- Name: gtest25 gtest25_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest25
    ADD CONSTRAINT gtest25_pkey PRIMARY KEY (a);


--
-- Name: gtest26 gtest26_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest26
    ADD CONSTRAINT gtest26_pkey PRIMARY KEY (a);


--
-- Name: gtest2 gtest2_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest2
    ADD CONSTRAINT gtest2_pkey PRIMARY KEY (a);


--
-- Name: gtest_tableoid gtest_tableoid_pkey; Type: CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest_tableoid
    ADD CONSTRAINT gtest_tableoid_pkey PRIMARY KEY (a);


--
-- Name: gtest20b chk; Type: CHECK CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE generated_virtual_tests.gtest20b
    ADD CONSTRAINT chk CHECK ((b < 50)) NOT VALID;


--
-- Name: gtest0 gtest0_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest0
    ADD CONSTRAINT gtest0_pkey PRIMARY KEY (a);


--
-- Name: gtest10 gtest10_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest10
    ADD CONSTRAINT gtest10_pkey PRIMARY KEY (a);


--
-- Name: gtest10a gtest10a_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest10a
    ADD CONSTRAINT gtest10a_pkey PRIMARY KEY (a);


--
-- Name: gtest1 gtest1_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest1
    ADD CONSTRAINT gtest1_pkey PRIMARY KEY (a);


--
-- Name: gtest20 gtest20_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest20
    ADD CONSTRAINT gtest20_pkey PRIMARY KEY (a);


--
-- Name: gtest20a gtest20a_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest20a
    ADD CONSTRAINT gtest20a_pkey PRIMARY KEY (a);


--
-- Name: gtest20b gtest20b_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest20b
    ADD CONSTRAINT gtest20b_pkey PRIMARY KEY (a);


--
-- Name: gtest21a gtest21a_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest21a
    ADD CONSTRAINT gtest21a_pkey PRIMARY KEY (a);


--
-- Name: gtest23a gtest23a_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest23a
    ADD CONSTRAINT gtest23a_pkey PRIMARY KEY (x);


--
-- Name: gtest24at gtest24at_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest24at
    ADD CONSTRAINT gtest24at_pkey PRIMARY KEY (a);


--
-- Name: gtest24ata gtest24ata_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest24ata
    ADD CONSTRAINT gtest24ata_pkey PRIMARY KEY (a);


--
-- Name: gtest25 gtest25_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest25
    ADD CONSTRAINT gtest25_pkey PRIMARY KEY (a);


--
-- Name: gtest26 gtest26_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest26
    ADD CONSTRAINT gtest26_pkey PRIMARY KEY (a);


--
-- Name: gtest2 gtest2_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest2
    ADD CONSTRAINT gtest2_pkey PRIMARY KEY (a);


--
-- Name: gtest_tableoid gtest_tableoid_pkey; Type: CONSTRAINT; Schema: generated_virtual_tests; Owner: -
--

ALTER TABLE ONLY generated_virtual_tests.gtest_tableoid
    ADD CONSTRAINT gtest_tableoid_pkey PRIMARY KEY (a);


--
-- Name: atnnpart1 atnnpart1_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.atnnpart1
    ADD CONSTRAINT atnnpart1_pkey PRIMARY KEY (id);


--
-- Name: atnotnull1 atnotnull1_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.atnotnull1
    ADD CONSTRAINT atnotnull1_pkey PRIMARY KEY (c);


--
-- Name: ne_check_tbl check_con; Type: CHECK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.ne_check_tbl
    ADD CONSTRAINT check_con CHECK ((x > 3)) NOT ENFORCED;


--
-- Name: cnn_uq cnn_uq_idx; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.cnn_uq
    ADD CONSTRAINT cnn_uq_idx UNIQUE (a);


--
-- Name: comment_test comment_test_pk; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.comment_test
    ADD CONSTRAINT comment_test_pk PRIMARY KEY (id);


--
-- Name: CONSTRAINT comment_test_pk ON comment_test; Type: COMMENT; Schema: public; Owner: -
--

COMMENT ON CONSTRAINT comment_test_pk ON public.comment_test IS 'PRIMARY KEY constraint of comment_test';


--
-- Name: constr_parent2 constr_parent2_a_not_null; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.constr_parent2
    ADD CONSTRAINT constr_parent2_a_not_null NOT NULL a NOT VALID;


--
-- Name: CONSTRAINT constr_parent2_a_not_null ON constr_parent2; Type: COMMENT; Schema: public; Owner: -
--

COMMENT ON CONSTRAINT constr_parent2_a_not_null ON public.constr_parent2 IS 'this constraint is invalid';


--
-- Name: constr_parent constr_parent_a_not_null; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.constr_parent
    ADD CONSTRAINT constr_parent_a_not_null NOT NULL a NOT VALID;


--
-- Name: atnnparted dummy_constr; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.atnnparted
    ADD CONSTRAINT dummy_constr NOT NULL id NOT VALID;


--
-- Name: emp1 emp1_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.emp1
    ADD CONSTRAINT emp1_pkey PRIMARY KEY (id);


--
-- Name: fk_notpartitioned_pk fk_notpartitioned_pk_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_notpartitioned_pk
    ADD CONSTRAINT fk_notpartitioned_pk_pkey PRIMARY KEY (a, b);


--
-- Name: idx_excl_part idxpart_id_data_excl; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.idx_excl_part
    ADD CONSTRAINT idxpart_id_data_excl EXCLUDE USING gist (a WITH =, b WITH &&);


--
-- Name: idx_excl_part_1 idxpart_1_id_data_excl; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.idx_excl_part_1
    ADD CONSTRAINT idxpart_1_id_data_excl EXCLUDE USING gist (a WITH =, b WITH &&);


--
-- Name: idxpart_another idxpart_another_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.idxpart_another
    ADD CONSTRAINT idxpart_another_pkey PRIMARY KEY (a, b);


--
-- Name: idxpart_another_1 idxpart_another_1_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.idxpart_another_1
    ADD CONSTRAINT idxpart_another_1_pkey PRIMARY KEY (a, b);


--
-- Name: invalid_check_con inh_check_constraint; Type: CHECK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.invalid_check_con
    ADD CONSTRAINT inh_check_constraint CHECK ((f1 > 0)) NOT VALID;


--
-- Name: inhx inhx_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.inhx
    ADD CONSTRAINT inhx_pkey PRIMARY KEY (xx);


--
-- Name: constraint_comments_dom inv_ck; Type: CHECK CONSTRAINT; Schema: public; Owner: -
--

ALTER DOMAIN public.constraint_comments_dom
    ADD CONSTRAINT inv_ck CHECK ((VALUE > 0)) NOT VALID;


--
-- Name: CONSTRAINT inv_ck ON DOMAIN constraint_comments_dom; Type: COMMENT; Schema: public; Owner: -
--

COMMENT ON CONSTRAINT inv_ck ON DOMAIN public.constraint_comments_dom IS 'comment on invalid constraint';


--
-- Name: mvtest_t mvtest_t_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.mvtest_t
    ADD CONSTRAINT mvtest_t_pkey PRIMARY KEY (id);


--
-- Name: insert_tbl ne_insert_tbl_con; Type: CHECK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.insert_tbl
    ADD CONSTRAINT ne_insert_tbl_con CHECK (((x + z) = 1)) NOT ENFORCED;


--
-- Name: notnull_parent_upg nn; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.notnull_parent_upg
    ADD CONSTRAINT nn NOT NULL a NOT VALID;


--
-- Name: notnull_tbl1_upg nn; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.notnull_tbl1_upg
    ADD CONSTRAINT nn NOT NULL a NOT VALID;


--
-- Name: notnull_part1_upg notnull_con; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.notnull_part1_upg
    ADD CONSTRAINT notnull_con NOT NULL a NOT VALID;


--
-- Name: notnull_tbl4_cld2 notnull_tbl4_cld2_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notnull_tbl4_cld2
    ADD CONSTRAINT notnull_tbl4_cld2_pkey PRIMARY KEY (a) DEFERRABLE;


--
-- Name: notnull_tbl4_cld3 notnull_tbl4_cld3_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notnull_tbl4_cld3
    ADD CONSTRAINT notnull_tbl4_cld3_pkey PRIMARY KEY (a) DEFERRABLE;


--
-- Name: notnull_tbl4_lk2 notnull_tbl4_lk2_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notnull_tbl4_lk2
    ADD CONSTRAINT notnull_tbl4_lk2_pkey PRIMARY KEY (a) DEFERRABLE INITIALLY DEFERRED;


--
-- Name: notnull_tbl4_lk3 notnull_tbl4_lk3_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notnull_tbl4_lk3
    ADD CONSTRAINT notnull_tbl4_lk3_pkey PRIMARY KEY (a) DEFERRABLE INITIALLY DEFERRED;


--
-- Name: notnull_tbl4 notnull_tbl4_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.notnull_tbl4
    ADD CONSTRAINT notnull_tbl4_pkey PRIMARY KEY (a) DEFERRABLE INITIALLY DEFERRED;


--
-- Name: nv_child_2010 nv_child_2010_d_check; Type: CHECK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.nv_child_2010
    ADD CONSTRAINT nv_child_2010_d_check CHECK (((d >= '2010-01-01'::date) AND (d <= '2010-12-31'::date))) NOT VALID;


--
-- Name: nv_parent nv_parent_d_check; Type: CHECK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.nv_parent
    ADD CONSTRAINT nv_parent_d_check CHECK (((d >= '2001-01-01'::date) AND (d <= '2099-12-31'::date))) NOT VALID;


--
-- Name: parted_self_fk parted_self_fk_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.parted_self_fk
    ADD CONSTRAINT parted_self_fk_pkey PRIMARY KEY (id);


--
-- Name: part1_self_fk part1_self_fk_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.part1_self_fk
    ADD CONSTRAINT part1_self_fk_pkey PRIMARY KEY (id);


--
-- Name: part2_self_fk part2_self_fk_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.part2_self_fk
    ADD CONSTRAINT part2_self_fk_pkey PRIMARY KEY (id);


--
-- Name: part3_self_fk part3_self_fk_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.part3_self_fk
    ADD CONSTRAINT part3_self_fk_pkey PRIMARY KEY (id);


--
-- Name: part32_self_fk part32_self_fk_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.part32_self_fk
    ADD CONSTRAINT part32_self_fk_pkey PRIMARY KEY (id);


--
-- Name: part33_self_fk part33_self_fk_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.part33_self_fk
    ADD CONSTRAINT part33_self_fk_pkey PRIMARY KEY (id);


--
-- Name: pp1 pp1_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.pp1
    ADD CONSTRAINT pp1_pkey PRIMARY KEY (f1);


--
-- Name: regress_constr_partition1 regress_constr_partition1_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.regress_constr_partition1
    ADD CONSTRAINT regress_constr_partition1_pkey PRIMARY KEY (a);


--
-- Name: renamecolumn renamecolumn_x_check; Type: CHECK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.renamecolumn
    ADD CONSTRAINT renamecolumn_x_check CHECK ((x > 0)) NOT ENFORCED;


--
-- Name: rule_and_refint_t1 rule_and_refint_t1_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.rule_and_refint_t1
    ADD CONSTRAINT rule_and_refint_t1_pkey PRIMARY KEY (id1a, id1b);


--
-- Name: rule_and_refint_t2 rule_and_refint_t2_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.rule_and_refint_t2
    ADD CONSTRAINT rule_and_refint_t2_pkey PRIMARY KEY (id2a, id2c);


--
-- Name: rule_and_refint_t3 rule_and_refint_t3_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.rule_and_refint_t3
    ADD CONSTRAINT rule_and_refint_t3_pkey PRIMARY KEY (id3a, id3b, id3c);


--
-- Name: sj sj_a_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sj
    ADD CONSTRAINT sj_a_key UNIQUE (a);


--
-- Name: sj sj_c_key; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.sj
    ADD CONSTRAINT sj_c_key UNIQUE (c);


--
-- Name: skip_wal_skip_rewrite_index skip_wal_skip_rewrite_index_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.skip_wal_skip_rewrite_index
    ADD CONSTRAINT skip_wal_skip_rewrite_index_pkey PRIMARY KEY (c);


--
-- Name: test_range_excl test_range_excl_room_during_excl; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_range_excl
    ADD CONSTRAINT test_range_excl_room_during_excl EXCLUDE USING gist (room WITH =, during WITH &&);


--
-- Name: test_range_excl test_range_excl_speaker_during_excl; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.test_range_excl
    ADD CONSTRAINT test_range_excl_speaker_during_excl EXCLUDE USING gist (speaker WITH =, during WITH &&);


--
-- Name: trigger_parted trigger_parted_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.trigger_parted
    ADD CONSTRAINT trigger_parted_pkey PRIMARY KEY (a);


--
-- Name: trigger_parted_p1 trigger_parted_p1_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.trigger_parted_p1
    ADD CONSTRAINT trigger_parted_p1_pkey PRIMARY KEY (a);


--
-- Name: trigger_parted_p1_1 trigger_parted_p1_1_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.trigger_parted_p1_1
    ADD CONSTRAINT trigger_parted_p1_1_pkey PRIMARY KEY (a);


--
-- Name: trigger_parted_p2 trigger_parted_p2_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.trigger_parted_p2
    ADD CONSTRAINT trigger_parted_p2_pkey PRIMARY KEY (a);


--
-- Name: trigger_parted_p2_2 trigger_parted_p2_2_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.trigger_parted_p2_2
    ADD CONSTRAINT trigger_parted_p2_2_pkey PRIMARY KEY (a);


--
-- Name: view_base_table view_base_table_pkey; Type: CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.view_base_table
    ADD CONSTRAINT view_base_table_pkey PRIMARY KEY (key);


--
-- Name: pk pk_pkey; Type: CONSTRAINT; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk
    ADD CONSTRAINT pk_pkey PRIMARY KEY (a);


--
-- Name: pk1 pk1_pkey; Type: CONSTRAINT; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk1
    ADD CONSTRAINT pk1_pkey PRIMARY KEY (a);


--
-- Name: pk2 pk2_pkey; Type: CONSTRAINT; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk2
    ADD CONSTRAINT pk2_pkey PRIMARY KEY (a);


--
-- Name: pk3 pk3_pkey; Type: CONSTRAINT; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk3
    ADD CONSTRAINT pk3_pkey PRIMARY KEY (a);


--
-- Name: pk4 pk4_pkey; Type: CONSTRAINT; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk4
    ADD CONSTRAINT pk4_pkey PRIMARY KEY (a);


--
-- Name: pk5 pk5_pkey; Type: CONSTRAINT; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk5
    ADD CONSTRAINT pk5_pkey PRIMARY KEY (a);


--
-- Name: pk51 pk51_pkey; Type: CONSTRAINT; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk51
    ADD CONSTRAINT pk51_pkey PRIMARY KEY (a);


--
-- Name: pk52 pk52_pkey; Type: CONSTRAINT; Schema: regress_indexing; Owner: -
--

ALTER TABLE ONLY regress_indexing.pk52
    ADD CONSTRAINT pk52_pkey PRIMARY KEY (a);


--
-- Name: gtest22c_b_idx; Type: INDEX; Schema: generated_stored_tests; Owner: -
--

CREATE INDEX gtest22c_b_idx ON generated_stored_tests.gtest22c USING btree (b);


--
-- Name: gtest22c_expr_idx; Type: INDEX; Schema: generated_stored_tests; Owner: -
--

CREATE INDEX gtest22c_expr_idx ON generated_stored_tests.gtest22c USING btree (((b * 3)));


--
-- Name: gtest22c_pred_idx; Type: INDEX; Schema: generated_stored_tests; Owner: -
--

CREATE INDEX gtest22c_pred_idx ON generated_stored_tests.gtest22c USING btree (a) WHERE (b > 0);


--
-- Name: alter_idx_rename_test_parted_idx_3; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX alter_idx_rename_test_parted_idx_3 ON ONLY public.alter_idx_rename_test_parted_2 USING btree (a);


--
-- Name: botharrayidx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX botharrayidx ON public.array_index_op_test USING gin (i, t);


--
-- Name: comment_test_child_fk; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX comment_test_child_fk ON public.comment_test_child USING btree (id);


--
-- Name: INDEX comment_test_child_fk; Type: COMMENT; Schema: public; Owner: -
--

COMMENT ON INDEX public.comment_test_child_fk IS 'Index backing the FOREIGN KEY of comment_test_child';


--
-- Name: comment_test_index; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX comment_test_index ON public.comment_test USING btree (indexed_col);


--
-- Name: INDEX comment_test_index; Type: COMMENT; Schema: public; Owner: -
--

COMMENT ON INDEX public.comment_test_index IS 'Simple index on comment_test';


--
-- Name: INDEX comment_test_pk; Type: COMMENT; Schema: public; Owner: -
--

COMMENT ON INDEX public.comment_test_pk IS 'Index backing the PRIMARY KEY of comment_test';


--
-- Name: covidxpart_a_b_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX covidxpart_a_b_idx ON ONLY public.covidxpart USING btree (a) INCLUDE (b);


--
-- Name: covidxpart1_a_b_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX covidxpart1_a_b_idx ON public.covidxpart1 USING btree (a) INCLUDE (b);


--
-- Name: covidxpart2_a_b_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX covidxpart2_a_b_idx ON public.covidxpart2 USING btree (a) INCLUDE (b);


--
-- Name: covidxpart3_a_b_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX covidxpart3_a_b_idx ON public.covidxpart3 USING btree (a) INCLUDE (b);


--
-- Name: covidxpart4_a_b_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX covidxpart4_a_b_idx ON public.covidxpart4 USING btree (a) INCLUDE (b);


--
-- Name: covidxpart4_a_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX covidxpart4_a_idx ON public.covidxpart4 USING btree (a);


--
-- Name: dupindexcols_i; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX dupindexcols_i ON public.dupindexcols USING btree (f1, id, f1 text_pattern_ops);


--
-- Name: emp1_expr_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX emp1_expr_idx ON public.emp1 USING btree (((id * id)));


--
-- Name: func_index_index; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX func_index_index ON public.func_index_heap USING btree (((f1 || f2)));


--
-- Name: gin_relopts_test; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX gin_relopts_test ON public.array_index_op_test USING gin (i) WITH (fastupdate='on', gin_pending_list_limit='128');


--
-- Name: grect2ind; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX grect2ind ON public.fast_emp4000 USING gist (home_base);


--
-- Name: idxpart_a_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idxpart_a_idx ON ONLY public.idxpart USING btree (a);


--
-- Name: idxpart1_a_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idxpart1_a_idx ON public.idxpart1 USING btree (a);


--
-- Name: idxpart2_a_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idxpart2_a_idx ON ONLY public.idxpart2 USING btree (a);


--
-- Name: idxpart22_a_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idxpart22_a_idx ON public.idxpart22 USING btree (a);


--
-- Name: idxpart3_a_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idxpart3_a_idx ON ONLY public.idxpart3 USING btree (a);


--
-- Name: idxpart31_a_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idxpart31_a_idx ON public.idxpart31 USING btree (a);


--
-- Name: idxpart32_a_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX idxpart32_a_idx ON public.idxpart32 USING btree (a);


--
-- Name: iix; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX iix ON public.ihighway USING btree (name);


--
-- Name: mvtest_aa; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX mvtest_aa ON public.mvtest_bb USING btree (grandtot);


--
-- Name: mvtest_tm_type; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX mvtest_tm_type ON public.mvtest_tm USING btree (type);


--
-- Name: mvtest_tvmm_expr; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX mvtest_tvmm_expr ON public.mvtest_tvmm USING btree (((grandtot > (0)::numeric)));


--
-- Name: mvtest_tvmm_pred; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX mvtest_tvmm_pred ON public.mvtest_tvmm USING btree (grandtot) WHERE (grandtot < (0)::numeric);


--
-- Name: nummultirange_test_btree; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX nummultirange_test_btree ON public.nummultirange_test USING btree (nmr);


--
-- Name: numrange_test_btree; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX numrange_test_btree ON public.numrange_test USING btree (nr);


--
-- Name: onek2_stu1_prtl; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX onek2_stu1_prtl ON public.onek2 USING btree (stringu1) WHERE ((stringu1 >= 'J'::name) AND (stringu1 < 'K'::name));


--
-- Name: onek2_u1_prtl; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX onek2_u1_prtl ON public.onek2 USING btree (unique1) WHERE ((unique1 < 20) OR (unique1 > 980));


--
-- Name: onek2_u2_prtl; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX onek2_u2_prtl ON public.onek2 USING btree (unique2) WHERE (stringu1 < 'B'::name);


--
-- Name: onek_hundred; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX onek_hundred ON public.onek USING btree (hundred);


--
-- Name: onek_stringu1; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX onek_stringu1 ON public.onek USING btree (stringu1);


--
-- Name: onek_unique1; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX onek_unique1 ON public.onek USING btree (unique1);


--
-- Name: onek_unique2; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX onek_unique2 ON public.onek USING btree (unique2);


--
-- Name: regress_constr_partitioned_a_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX regress_constr_partitioned_a_idx ON ONLY public.regress_constr_partitioned USING btree (a);


--
-- Name: rix; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX rix ON public.road USING btree (name);


--
-- Name: six; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX six ON public.shighway USING btree (name);


--
-- Name: sj_t2_id_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX sj_t2_id_idx ON public.sj_t2 USING btree (id);


--
-- Name: sj_t3_a_id_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX sj_t3_a_id_idx ON public.sj_t3 USING btree (a, id);


--
-- Name: sk_a_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX sk_a_idx ON public.sk USING btree (a);


--
-- Name: sl_a_b_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE UNIQUE INDEX sl_a_b_idx ON public.sl USING btree (a, b);


--
-- Name: tenk1_hundred; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX tenk1_hundred ON public.tenk1 USING btree (hundred);


--
-- Name: tenk1_thous_tenthous; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX tenk1_thous_tenthous ON public.tenk1 USING btree (thousand, tenthous);


--
-- Name: tenk1_unique1; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX tenk1_unique1 ON public.tenk1 USING btree (unique1);


--
-- Name: tenk1_unique2; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX tenk1_unique2 ON public.tenk1 USING btree (unique2);


--
-- Name: tenk2_hundred; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX tenk2_hundred ON public.tenk2 USING btree (hundred);


--
-- Name: tenk2_unique1; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX tenk2_unique1 ON public.tenk2 USING btree (unique1);


--
-- Name: tenk2_unique2; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX tenk2_unique2 ON public.tenk2 USING btree (unique2);


--
-- Name: test_range_gist_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX test_range_gist_idx ON public.test_range_gist USING gist (ir);


--
-- Name: test_range_spgist_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX test_range_spgist_idx ON public.test_range_spgist USING spgist (ir);


--
-- Name: test_storage_idx; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX test_storage_idx ON public.test_storage USING btree (b, a);


--
-- Name: textrange_test_btree; Type: INDEX; Schema: public; Owner: -
--

CREATE INDEX textrange_test_btree ON public.textrange_test USING btree (tr);


--
-- Name: pk1_pkey; Type: INDEX ATTACH; Schema: fkpart3; Owner: -
--

ALTER INDEX fkpart3.pk_pkey ATTACH PARTITION fkpart3.pk1_pkey;


--
-- Name: pk2_pkey; Type: INDEX ATTACH; Schema: fkpart3; Owner: -
--

ALTER INDEX fkpart3.pk_pkey ATTACH PARTITION fkpart3.pk2_pkey;


--
-- Name: pk3_pkey; Type: INDEX ATTACH; Schema: fkpart3; Owner: -
--

ALTER INDEX fkpart3.pk_pkey ATTACH PARTITION fkpart3.pk3_pkey;


--
-- Name: pk4_pkey; Type: INDEX ATTACH; Schema: fkpart3; Owner: -
--

ALTER INDEX fkpart3.pk_pkey ATTACH PARTITION fkpart3.pk4_pkey;


--
-- Name: pk51_pkey; Type: INDEX ATTACH; Schema: fkpart3; Owner: -
--

ALTER INDEX fkpart3.pk5_pkey ATTACH PARTITION fkpart3.pk51_pkey;


--
-- Name: pk52_pkey; Type: INDEX ATTACH; Schema: fkpart3; Owner: -
--

ALTER INDEX fkpart3.pk5_pkey ATTACH PARTITION fkpart3.pk52_pkey;


--
-- Name: pk5_pkey; Type: INDEX ATTACH; Schema: fkpart3; Owner: -
--

ALTER INDEX fkpart3.pk_pkey ATTACH PARTITION fkpart3.pk5_pkey;


--
-- Name: droppk1_pkey; Type: INDEX ATTACH; Schema: fkpart4; Owner: -
--

ALTER INDEX fkpart4.droppk_pkey ATTACH PARTITION fkpart4.droppk1_pkey;


--
-- Name: droppk2_d_pkey; Type: INDEX ATTACH; Schema: fkpart4; Owner: -
--

ALTER INDEX fkpart4.droppk2_pkey ATTACH PARTITION fkpart4.droppk2_d_pkey;


--
-- Name: droppk2_pkey; Type: INDEX ATTACH; Schema: fkpart4; Owner: -
--

ALTER INDEX fkpart4.droppk_pkey ATTACH PARTITION fkpart4.droppk2_pkey;


--
-- Name: droppk_d_pkey; Type: INDEX ATTACH; Schema: fkpart4; Owner: -
--

ALTER INDEX fkpart4.droppk_pkey ATTACH PARTITION fkpart4.droppk_d_pkey;


--
-- Name: pk11_pkey; Type: INDEX ATTACH; Schema: fkpart5; Owner: -
--

ALTER INDEX fkpart5.pk1_pkey ATTACH PARTITION fkpart5.pk11_pkey;


--
-- Name: pk1_pkey; Type: INDEX ATTACH; Schema: fkpart5; Owner: -
--

ALTER INDEX fkpart5.pk_pkey ATTACH PARTITION fkpart5.pk1_pkey;


--
-- Name: pk2_pkey; Type: INDEX ATTACH; Schema: fkpart5; Owner: -
--

ALTER INDEX fkpart5.pk_pkey ATTACH PARTITION fkpart5.pk2_pkey;


--
-- Name: pk31_pkey; Type: INDEX ATTACH; Schema: fkpart5; Owner: -
--

ALTER INDEX fkpart5.pk3_pkey ATTACH PARTITION fkpart5.pk31_pkey;


--
-- Name: pk32_pkey; Type: INDEX ATTACH; Schema: fkpart5; Owner: -
--

ALTER INDEX fkpart5.pk3_pkey ATTACH PARTITION fkpart5.pk32_pkey;


--
-- Name: pk3_pkey; Type: INDEX ATTACH; Schema: fkpart5; Owner: -
--

ALTER INDEX fkpart5.pk_pkey ATTACH PARTITION fkpart5.pk3_pkey;


--
-- Name: pk11_pkey; Type: INDEX ATTACH; Schema: fkpart6; Owner: -
--

ALTER INDEX fkpart6.pk1_pkey ATTACH PARTITION fkpart6.pk11_pkey;


--
-- Name: pk12_pkey; Type: INDEX ATTACH; Schema: fkpart6; Owner: -
--

ALTER INDEX fkpart6.pk1_pkey ATTACH PARTITION fkpart6.pk12_pkey;


--
-- Name: pk1_pkey; Type: INDEX ATTACH; Schema: fkpart6; Owner: -
--

ALTER INDEX fkpart6.pk_pkey ATTACH PARTITION fkpart6.pk1_pkey;


--
-- Name: covidxpart1_a_b_idx; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.covidxpart_a_b_idx ATTACH PARTITION public.covidxpart1_a_b_idx;


--
-- Name: covidxpart2_a_b_idx; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.covidxpart_a_b_idx ATTACH PARTITION public.covidxpart2_a_b_idx;


--
-- Name: covidxpart3_a_b_idx; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.covidxpart_a_b_idx ATTACH PARTITION public.covidxpart3_a_b_idx;


--
-- Name: covidxpart4_a_b_idx; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.covidxpart_a_b_idx ATTACH PARTITION public.covidxpart4_a_b_idx;


--
-- Name: idxpart1_a_idx; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.idxpart_a_idx ATTACH PARTITION public.idxpart1_a_idx;


--
-- Name: idxpart22_a_idx; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.idxpart2_a_idx ATTACH PARTITION public.idxpart22_a_idx;


--
-- Name: idxpart2_a_idx; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.idxpart_a_idx ATTACH PARTITION public.idxpart2_a_idx;


--
-- Name: idxpart31_a_idx; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.idxpart3_a_idx ATTACH PARTITION public.idxpart31_a_idx;


--
-- Name: idxpart32_a_idx; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.idxpart3_a_idx ATTACH PARTITION public.idxpart32_a_idx;


--
-- Name: idxpart3_a_idx; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.idxpart_a_idx ATTACH PARTITION public.idxpart3_a_idx;


--
-- Name: idxpart_1_id_data_excl; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.idxpart_id_data_excl ATTACH PARTITION public.idxpart_1_id_data_excl;


--
-- Name: idxpart_another_1_pkey; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.idxpart_another_pkey ATTACH PARTITION public.idxpart_another_1_pkey;


--
-- Name: part1_self_fk_pkey; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.parted_self_fk_pkey ATTACH PARTITION public.part1_self_fk_pkey;


--
-- Name: part2_self_fk_pkey; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.parted_self_fk_pkey ATTACH PARTITION public.part2_self_fk_pkey;


--
-- Name: part32_self_fk_pkey; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.part3_self_fk_pkey ATTACH PARTITION public.part32_self_fk_pkey;


--
-- Name: part33_self_fk_pkey; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.part3_self_fk_pkey ATTACH PARTITION public.part33_self_fk_pkey;


--
-- Name: part3_self_fk_pkey; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.parted_self_fk_pkey ATTACH PARTITION public.part3_self_fk_pkey;


--
-- Name: regress_constr_partition1_pkey; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.regress_constr_partitioned_a_idx ATTACH PARTITION public.regress_constr_partition1_pkey;


--
-- Name: trigger_parted_p1_1_pkey; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.trigger_parted_p1_pkey ATTACH PARTITION public.trigger_parted_p1_1_pkey;


--
-- Name: trigger_parted_p1_pkey; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.trigger_parted_pkey ATTACH PARTITION public.trigger_parted_p1_pkey;


--
-- Name: trigger_parted_p2_2_pkey; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.trigger_parted_p2_pkey ATTACH PARTITION public.trigger_parted_p2_2_pkey;


--
-- Name: trigger_parted_p2_pkey; Type: INDEX ATTACH; Schema: public; Owner: -
--

ALTER INDEX public.trigger_parted_pkey ATTACH PARTITION public.trigger_parted_p2_pkey;


--
-- Name: pk1_pkey; Type: INDEX ATTACH; Schema: regress_indexing; Owner: -
--

ALTER INDEX regress_indexing.pk_pkey ATTACH PARTITION regress_indexing.pk1_pkey;


--
-- Name: pk2_pkey; Type: INDEX ATTACH; Schema: regress_indexing; Owner: -
--

ALTER INDEX regress_indexing.pk_pkey ATTACH PARTITION regress_indexing.pk2_pkey;


--
-- Name: pk3_pkey; Type: INDEX ATTACH; Schema: regress_indexing; Owner: -
--

ALTER INDEX regress_indexing.pk_pkey ATTACH PARTITION regress_indexing.pk3_pkey;


--
-- Name: pk4_pkey; Type: INDEX ATTACH; Schema: regress_indexing; Owner: -
--

ALTER INDEX regress_indexing.pk_pkey ATTACH PARTITION regress_indexing.pk4_pkey;


--
-- Name: pk51_pkey; Type: INDEX ATTACH; Schema: regress_indexing; Owner: -
--

ALTER INDEX regress_indexing.pk5_pkey ATTACH PARTITION regress_indexing.pk51_pkey;


--
-- Name: pk52_pkey; Type: INDEX ATTACH; Schema: regress_indexing; Owner: -
--

ALTER INDEX regress_indexing.pk5_pkey ATTACH PARTITION regress_indexing.pk52_pkey;


--
-- Name: pk5_pkey; Type: INDEX ATTACH; Schema: regress_indexing; Owner: -
--

ALTER INDEX regress_indexing.pk_pkey ATTACH PARTITION regress_indexing.pk5_pkey;


--
-- Name: key_dependent_view _RETURN; Type: RULE; Schema: public; Owner: -
--

CREATE OR REPLACE VIEW public.key_dependent_view AS
 SELECT key,
    data
   FROM public.view_base_table
  GROUP BY key;


--
-- Name: key_dependent_view_no_cols _RETURN; Type: RULE; Schema: public; Owner: -
--

CREATE OR REPLACE VIEW public.key_dependent_view_no_cols AS
 SELECT
   FROM public.view_base_table
  GROUP BY key
 HAVING (length((data)::text) > 0);


--
-- Name: gtest26 gtest12_01; Type: TRIGGER; Schema: generated_stored_tests; Owner: -
--

CREATE TRIGGER gtest12_01 BEFORE INSERT OR UPDATE ON generated_stored_tests.gtest26 FOR EACH ROW EXECUTE FUNCTION generated_stored_tests.gtest_trigger_func();


--
-- Name: gtest26 gtest12_02; Type: TRIGGER; Schema: generated_stored_tests; Owner: -
--

CREATE TRIGGER gtest12_02 BEFORE INSERT OR UPDATE ON generated_stored_tests.gtest26 FOR EACH ROW EXECUTE FUNCTION generated_stored_tests.gtest_trigger_func4();


--
-- Name: gtest26 gtest12_03; Type: TRIGGER; Schema: generated_stored_tests; Owner: -
--

CREATE TRIGGER gtest12_03 BEFORE INSERT OR UPDATE ON generated_stored_tests.gtest26 FOR EACH ROW EXECUTE FUNCTION generated_stored_tests.gtest_trigger_func();


--
-- Name: gtest26 gtest4; Type: TRIGGER; Schema: generated_stored_tests; Owner: -
--

CREATE TRIGGER gtest4 AFTER INSERT OR UPDATE ON generated_stored_tests.gtest26 FOR EACH ROW WHEN ((new.b < 0)) EXECUTE FUNCTION generated_stored_tests.gtest_trigger_func();


--
-- Name: gtest26 gtest12_01; Type: TRIGGER; Schema: generated_virtual_tests; Owner: -
--

CREATE TRIGGER gtest12_01 BEFORE INSERT OR UPDATE ON generated_virtual_tests.gtest26 FOR EACH ROW EXECUTE FUNCTION generated_virtual_tests.gtest_trigger_func();


--
-- Name: gtest26 gtest12_02; Type: TRIGGER; Schema: generated_virtual_tests; Owner: -
--

CREATE TRIGGER gtest12_02 BEFORE INSERT OR UPDATE ON generated_virtual_tests.gtest26 FOR EACH ROW EXECUTE FUNCTION generated_virtual_tests.gtest_trigger_func4();


--
-- Name: gtest26 gtest12_03; Type: TRIGGER; Schema: generated_virtual_tests; Owner: -
--

CREATE TRIGGER gtest12_03 BEFORE INSERT OR UPDATE ON generated_virtual_tests.gtest26 FOR EACH ROW EXECUTE FUNCTION generated_virtual_tests.gtest_trigger_func();


--
-- Name: gtest26 gtest4; Type: TRIGGER; Schema: generated_virtual_tests; Owner: -
--

CREATE TRIGGER gtest4 AFTER INSERT OR UPDATE ON generated_virtual_tests.gtest26 FOR EACH ROW WHEN ((new.b < 0)) EXECUTE FUNCTION generated_virtual_tests.gtest_trigger_func();


--
-- Name: trigger_parted aft_row; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER aft_row AFTER INSERT OR UPDATE ON public.trigger_parted FOR EACH ROW EXECUTE FUNCTION public.trigger_parted_trigfunc();


--
-- Name: trigger_parted_p2 aft_row; Type: TRIGGER; Schema: public; Owner: -
--


ALTER TABLE public.trigger_parted_p2 DISABLE TRIGGER aft_row;


--
-- Name: trigger_parted_p2_2 aft_row; Type: TRIGGER; Schema: public; Owner: -
--


ALTER TABLE public.trigger_parted_p2_2 ENABLE ALWAYS TRIGGER aft_row;


--
-- Name: main_table after_ins_stmt_trig; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER after_ins_stmt_trig AFTER INSERT ON public.main_table FOR EACH STATEMENT EXECUTE FUNCTION public.trigger_func('after_ins_stmt');


--
-- Name: main_table after_upd_a_b_row_trig; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER after_upd_a_b_row_trig AFTER UPDATE OF a, b ON public.main_table FOR EACH ROW EXECUTE FUNCTION public.trigger_func('after_upd_a_b_row');


--
-- Name: main_table after_upd_b_row_trig; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER after_upd_b_row_trig AFTER UPDATE OF b ON public.main_table FOR EACH ROW EXECUTE FUNCTION public.trigger_func('after_upd_b_row');


--
-- Name: main_table after_upd_b_stmt_trig; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER after_upd_b_stmt_trig AFTER UPDATE OF b ON public.main_table FOR EACH STATEMENT EXECUTE FUNCTION public.trigger_func('after_upd_b_stmt');


--
-- Name: main_table after_upd_stmt_trig; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER after_upd_stmt_trig AFTER UPDATE ON public.main_table FOR EACH STATEMENT EXECUTE FUNCTION public.trigger_func('after_upd_stmt');


--
-- Name: main_table before_ins_stmt_trig; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER before_ins_stmt_trig BEFORE INSERT ON public.main_table FOR EACH STATEMENT EXECUTE FUNCTION public.trigger_func('before_ins_stmt');


--
-- Name: main_table before_upd_a_stmt_trig; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER before_upd_a_stmt_trig BEFORE UPDATE OF a ON public.main_table FOR EACH STATEMENT EXECUTE FUNCTION public.trigger_func('before_upd_a_stmt');


--
-- Name: bar1 xtrig; Type: TRIGGER; Schema: public; Owner: -
--

CREATE TRIGGER xtrig AFTER UPDATE ON public.bar1 REFERENCING OLD TABLE AS old FOR EACH STATEMENT EXECUTE FUNCTION public.xtrig();


--
-- Name: fk fk_a_fkey; Type: FK CONSTRAINT; Schema: fkpart3; Owner: -
--

ALTER TABLE fkpart3.fk
    ADD CONSTRAINT fk_a_fkey FOREIGN KEY (a) REFERENCES fkpart3.pk(a);


--
-- Name: dropfk dropfk_a_fkey; Type: FK CONSTRAINT; Schema: fkpart4; Owner: -
--

ALTER TABLE ONLY fkpart4.dropfk
    ADD CONSTRAINT dropfk_a_fkey FOREIGN KEY (a) REFERENCES fkpart4.droppk(a);


--
-- Name: fk fk_a_fkey; Type: FK CONSTRAINT; Schema: fkpart5; Owner: -
--

ALTER TABLE fkpart5.fk
    ADD CONSTRAINT fk_a_fkey FOREIGN KEY (a) REFERENCES fkpart5.pk(a);


--
-- Name: gtest23q gtest23q_b_fkey; Type: FK CONSTRAINT; Schema: generated_stored_tests; Owner: -
--

ALTER TABLE ONLY generated_stored_tests.gtest23q
    ADD CONSTRAINT gtest23q_b_fkey FOREIGN KEY (b) REFERENCES generated_stored_tests.gtest23p(y);


--
-- Name: comment_test_child comment_test_child_fk; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.comment_test_child
    ADD CONSTRAINT comment_test_child_fk FOREIGN KEY (id) REFERENCES public.comment_test(id);


--
-- Name: CONSTRAINT comment_test_child_fk ON comment_test_child; Type: COMMENT; Schema: public; Owner: -
--

COMMENT ON CONSTRAINT comment_test_child_fk ON public.comment_test_child IS 'FOREIGN KEY constraint of comment_test_child';


--
-- Name: fk_partitioned_fk_4_2 fk_partitioned_fk_4_2_a_b_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_partitioned_fk_4_2
    ADD CONSTRAINT fk_partitioned_fk_4_2_a_b_fkey FOREIGN KEY (a, b) REFERENCES public.fk_notpartitioned_pk(a, b) ON UPDATE SET NULL;


--
-- Name: fk_partitioned_fk_5_1 fk_partitioned_fk_5_1_a_b_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.fk_partitioned_fk_5_1
    ADD CONSTRAINT fk_partitioned_fk_5_1_a_b_fkey FOREIGN KEY (a, b) REFERENCES public.fk_notpartitioned_pk(a, b);


--
-- Name: fk_partitioned_fk_5 fk_partitioned_fk_5_a_b_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.fk_partitioned_fk_5
    ADD CONSTRAINT fk_partitioned_fk_5_a_b_fkey FOREIGN KEY (a, b) REFERENCES public.fk_notpartitioned_pk(a, b) ON UPDATE CASCADE ON DELETE CASCADE DEFERRABLE;


--
-- Name: fk_partitioned_fk_5 fk_partitioned_fk_5_a_b_fkey1; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.fk_partitioned_fk_5
    ADD CONSTRAINT fk_partitioned_fk_5_a_b_fkey1 FOREIGN KEY (a, b) REFERENCES public.fk_notpartitioned_pk(a, b) MATCH FULL ON UPDATE CASCADE ON DELETE CASCADE;


--
-- Name: fk_partitioned_fk fk_partitioned_fk_a_b_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.fk_partitioned_fk
    ADD CONSTRAINT fk_partitioned_fk_a_b_fkey FOREIGN KEY (a, b) REFERENCES public.fk_notpartitioned_pk(a, b) ON UPDATE CASCADE ON DELETE CASCADE;


--
-- Name: parted_self_fk parted_self_fk_id_abc_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE public.parted_self_fk
    ADD CONSTRAINT parted_self_fk_id_abc_fkey FOREIGN KEY (id_abc) REFERENCES public.parted_self_fk(id);


--
-- Name: rule_and_refint_t3 rule_and_refint_t3_id3a_id3b_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.rule_and_refint_t3
    ADD CONSTRAINT rule_and_refint_t3_id3a_id3b_fkey FOREIGN KEY (id3a, id3b) REFERENCES public.rule_and_refint_t1(id1a, id1b);


--
-- Name: rule_and_refint_t3 rule_and_refint_t3_id3a_id3c_fkey; Type: FK CONSTRAINT; Schema: public; Owner: -
--

ALTER TABLE ONLY public.rule_and_refint_t3
    ADD CONSTRAINT rule_and_refint_t3_id3a_id3c_fkey FOREIGN KEY (id3a, id3c) REFERENCES public.rule_and_refint_t2(id2a, id2c);


--
-- Name: rls_tbl p1; Type: POLICY; Schema: regress_rls_schema; Owner: -
--

CREATE POLICY p1 ON regress_rls_schema.rls_tbl USING ((c1 > 5));


--
-- Name: rls_tbl_force p1; Type: POLICY; Schema: regress_rls_schema; Owner: -
--

CREATE POLICY p1 ON regress_rls_schema.rls_tbl_force USING ((c1 = 5)) WITH CHECK ((c1 < 5));


--
-- Name: rls_tbl p2; Type: POLICY; Schema: regress_rls_schema; Owner: -
--

CREATE POLICY p2 ON regress_rls_schema.rls_tbl FOR SELECT USING ((c1 <= 3));


--
-- Name: rls_tbl_force p2; Type: POLICY; Schema: regress_rls_schema; Owner: -
--

CREATE POLICY p2 ON regress_rls_schema.rls_tbl_force FOR SELECT USING ((c1 = 8));


--
-- Name: rls_tbl p3; Type: POLICY; Schema: regress_rls_schema; Owner: -
--

CREATE POLICY p3 ON regress_rls_schema.rls_tbl FOR UPDATE USING ((c1 <= 3)) WITH CHECK ((c1 > 5));


--
-- Name: rls_tbl_force p3; Type: POLICY; Schema: regress_rls_schema; Owner: -
--

CREATE POLICY p3 ON regress_rls_schema.rls_tbl_force FOR UPDATE USING ((c1 = 8)) WITH CHECK ((c1 >= 5));


--
-- Name: rls_tbl p4; Type: POLICY; Schema: regress_rls_schema; Owner: -
--

CREATE POLICY p4 ON regress_rls_schema.rls_tbl FOR DELETE USING ((c1 <= 3));


--
-- Name: rls_tbl_force p4; Type: POLICY; Schema: regress_rls_schema; Owner: -
--

CREATE POLICY p4 ON regress_rls_schema.rls_tbl_force FOR DELETE USING ((c1 = 8));


--
-- Name: rls_tbl; Type: ROW SECURITY; Schema: regress_rls_schema; Owner: -
--

ALTER TABLE regress_rls_schema.rls_tbl ENABLE ROW LEVEL SECURITY;

--
-- Name: rls_tbl_force; Type: ROW SECURITY; Schema: regress_rls_schema; Owner: -
--

ALTER TABLE regress_rls_schema.rls_tbl_force ENABLE ROW LEVEL SECURITY;

--
-- PostgreSQL database dump complete
--


