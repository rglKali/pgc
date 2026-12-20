//! Result types of PostgreSQL's built-in functions: the common ones, with
//! the rules that give their result type from their arguments'.

use super::Typed;
use super::types::Type;

/// The result of a call to a built-in function, or `None` if pgc does not
/// know the function. `args` are the arguments' types.
pub(crate) fn call(name: &str, args: &[Typed], star: bool) -> Option<Typed> {
    let arg = |i: usize| args.get(i).map(|a| a.ty.clone()).unwrap_or(Type::Unknown);
    let any_null = args.iter().any(|a| a.nullable);
    // Strict functions are NULL when an argument is.
    let strict = |ty: Type| Some(Typed { ty, nullable: any_null });
    let not_null = |ty: Type| Some(Typed { ty, nullable: false });
    // Aggregates over no rows, and window functions over no row.
    let nullable = |ty: Type| Some(Typed { ty, nullable: true });
    let text = Type::builtin("text");
    match name {
        // Aggregates
        "count" => not_null(Type::builtin("int8")),
        "sum" => nullable(match arg(0).builtin_name() {
            Some("int2" | "int4") => Type::builtin("int8"),
            Some("int8" | "numeric") => Type::builtin("numeric"),
            Some("float4") => Type::builtin("float4"),
            Some("float8") => Type::builtin("float8"),
            Some("interval") => Type::builtin("interval"),
            Some("money") => Type::builtin("money"),
            _ => return None,
        }),
        "avg" => nullable(match arg(0).builtin_name() {
            Some("int2" | "int4" | "int8" | "numeric") => Type::builtin("numeric"),
            Some("float4" | "float8") => Type::builtin("float8"),
            Some("interval") => Type::builtin("interval"),
            _ => return None,
        }),
        "min" | "max" | "any_value" | "mode" => nullable(arg(0)),
        "bool_and" | "bool_or" | "every" => nullable(Type::builtin("bool")),
        "string_agg" => nullable(arg(0)),
        "array_agg" => nullable(match arg(0) {
            // array_agg of arrays adds a dimension, which is the same type.
            Type::Array(element) => Type::Array(element),
            other => Type::Array(Box::new(other)),
        }),
        "json_agg" | "json_object_agg" => nullable(Type::builtin("json")),
        "jsonb_agg" | "jsonb_object_agg" => nullable(Type::builtin("jsonb")),
        "stddev" | "stddev_pop" | "stddev_samp" | "variance" | "var_pop" | "var_samp" => {
            nullable(match arg(0).builtin_name() {
                Some("float4" | "float8") => Type::builtin("float8"),
                _ => Type::builtin("numeric"),
            })
        }
        "percentile_cont" => nullable(Type::builtin("float8")),
        "percentile_disc" => nullable(arg(0)),

        // Window functions
        "row_number" | "rank" | "dense_rank" | "ntile" => not_null(Type::builtin("int8")),
        "percent_rank" | "cume_dist" => not_null(Type::builtin("float8")),
        "lag" | "lead" | "first_value" | "last_value" | "nth_value" => nullable(arg(0)),

        // Text
        "lower" | "upper" | "initcap" | "btrim" | "ltrim" | "rtrim" | "trim" | "substr" | "substring"
        | "replace" | "left" | "right" | "repeat" | "lpad" | "rpad" | "reverse" | "md5" | "translate"
        | "regexp_replace" | "split_part" | "quote_ident" | "quote_literal" | "to_hex" | "chr"
        | "overlay" | "array_to_string" | "encode" | "unistr" | "normalize" => strict(text),
        "concat" | "concat_ws" | "format" | "quote_nullable" => not_null(text),
        "to_char" => strict(text),
        "length" | "char_length" | "character_length" | "octet_length" | "bit_length" | "strpos"
        | "position" | "ascii" => strict(Type::builtin("int4")),
        "starts_with" => strict(Type::builtin("bool")),
        "regexp_match" | "string_to_array" | "regexp_split_to_array" => strict(Type::Array(Box::new(text))),
        "decode" | "sha224" | "sha256" | "sha384" | "sha512" => strict(Type::builtin("bytea")),

        // Numbers
        "abs" | "ceil" | "ceiling" | "floor" | "sign" | "trunc" | "round" => {
            let ty = if arg(0).numeric_rank().is_some() { arg(0) } else { Type::builtin("numeric") };
            // round(numeric, int) and trunc(numeric, int) are numeric.
            let ty =
                if args.len() > 1 && ty.numeric_rank() != Some(4) { Type::builtin("numeric") } else { ty };
            strict(ty)
        }
        "sqrt" | "cbrt" | "exp" | "ln" | "log" | "log10" | "power" | "pow" | "degrees" | "radians"
        | "sin" | "cos" | "tan" | "asin" | "acos" | "atan" | "atan2" => strict(match arg(0).builtin_name() {
            Some("numeric") => Type::builtin("numeric"),
            _ => Type::builtin("float8"),
        }),
        "mod" | "gcd" | "lcm" => strict(arg(0)),
        "div" => strict(Type::builtin("numeric")),
        "random" => not_null(Type::builtin("float8")),
        "random_normal" => not_null(Type::builtin("float8")),
        "pi" => not_null(Type::builtin("float8")),
        "width_bucket" => strict(Type::builtin("int4")),
        "to_number" => strict(Type::builtin("numeric")),

        // Dates and times
        "now" | "transaction_timestamp" | "statement_timestamp" | "clock_timestamp" => {
            not_null(Type::builtin("timestamptz"))
        }
        "timeofday" => not_null(text),
        "date_trunc" | "date_bin" => strict(match args.len() {
            0 | 1 => return None,
            _ if arg(1).is_unknown() => Type::builtin("timestamptz"),
            _ => arg(1),
        }),
        "date_part" => strict(Type::builtin("float8")),
        "extract" => strict(Type::builtin("numeric")),
        "age" => strict(Type::builtin("interval")),
        "make_date" => strict(Type::builtin("date")),
        "make_time" => strict(Type::builtin("time")),
        "make_timestamp" => strict(Type::builtin("timestamp")),
        "make_timestamptz" => strict(Type::builtin("timestamptz")),
        "make_interval" | "justify_days" | "justify_hours" | "justify_interval" => {
            strict(Type::builtin("interval"))
        }
        "to_timestamp" => strict(Type::builtin("timestamptz")),
        "to_date" => strict(Type::builtin("date")),
        "isfinite" => strict(Type::builtin("bool")),

        // JSON
        "to_json" | "row_to_json" | "array_to_json" | "json_build_object" | "json_build_array"
        | "json_object" => not_null(Type::builtin("json")),
        "to_jsonb" | "jsonb_build_object" | "jsonb_build_array" | "jsonb_object" => {
            not_null(Type::builtin("jsonb"))
        }
        "jsonb_set"
        | "jsonb_set_lax"
        | "jsonb_insert"
        | "jsonb_strip_nulls"
        | "jsonb_path_query_first"
        | "jsonb_path_query_array" => strict(Type::builtin("jsonb")),
        "json_strip_nulls" => strict(Type::builtin("json")),
        "jsonb_pretty" | "json_typeof" | "jsonb_typeof" => strict(text),
        "json_extract_path_text" | "jsonb_extract_path_text" => nullable(text),
        "json_extract_path" => nullable(Type::builtin("json")),
        "jsonb_extract_path" => nullable(Type::builtin("jsonb")),
        "json_array_length" | "jsonb_array_length" => strict(Type::builtin("int4")),
        "jsonb_path_exists" | "jsonb_path_match" => strict(Type::builtin("bool")),

        // Arrays
        "array_length" | "array_upper" | "array_lower" | "array_ndims" | "cardinality" | "array_position" => {
            nullable(Type::builtin("int4"))
        }
        "array_positions" => strict(Type::Array(Box::new(Type::builtin("int4")))),
        "array_append" | "array_prepend" | "array_cat" | "array_remove" | "array_replace" | "trim_array"
        | "array_shuffle" | "array_reverse" | "array_sort" => {
            let array = if name == "array_prepend" { arg(1) } else { arg(0) };
            nullable(array)
        }
        "array_fill" => strict(Type::Array(Box::new(arg(0)))),

        // Identifiers and sequences
        "gen_random_uuid" | "uuidv4" | "uuidv7" => not_null(Type::builtin("uuid")),
        "nextval" | "currval" | "setval" | "lastval" => not_null(Type::builtin("int8")),
        // NULL when the column has no sequence.
        "pg_get_serial_sequence" => nullable(text.clone()),
        "txid_current" => not_null(Type::builtin("int8")),

        // Conditionals and others
        "num_nulls" | "num_nonnulls" => not_null(Type::builtin("int4")),
        "pg_typeof" => not_null(Type::builtin("regtype")),
        "current_setting" => nullable(text),
        "version" | "current_database" => not_null(text),
        "exists" => not_null(Type::builtin("bool")),
        "pg_notify" => not_null(Type::builtin("void")),
        _ if star => None,
        _ => None,
    }
}

/// Whether a built-in function is an aggregate, which makes one row of many.
pub(crate) fn is_aggregate(name: &str) -> bool {
    matches!(
        name,
        "count"
            | "sum"
            | "avg"
            | "min"
            | "max"
            | "any_value"
            | "mode"
            | "bool_and"
            | "bool_or"
            | "every"
            | "string_agg"
            | "array_agg"
            | "json_agg"
            | "json_object_agg"
            | "jsonb_agg"
            | "jsonb_object_agg"
            | "stddev"
            | "stddev_pop"
            | "stddev_samp"
            | "variance"
            | "var_pop"
            | "var_samp"
            | "percentile_cont"
            | "percentile_disc"
            | "bit_and"
            | "bit_or"
            | "bit_xor"
    )
}

/// The columns of a built-in set-returning function in `FROM`, or `None`
/// if pgc does not know it. A single column is named after the function.
pub(crate) fn table(name: &str, args: &[Typed]) -> Option<Vec<(String, Typed)>> {
    let arg = |i: usize| args.get(i).map(|a| a.ty.clone()).unwrap_or(Type::Unknown);
    let one = |ty: Type, nullable: bool| Some(vec![(name.to_string(), Typed { ty, nullable })]);
    let text = || Type::builtin("text");
    match name {
        "unnest" => one(arg(0).element().cloned().unwrap_or(Type::Unknown), true),
        "generate_series" => one(
            match arg(0).builtin_name() {
                Some("timestamp" | "timestamptz" | "date") => {
                    if arg(0).is("timestamp") {
                        Type::builtin("timestamp")
                    } else {
                        Type::builtin("timestamptz")
                    }
                }
                Some("int8") => Type::builtin("int8"),
                Some("numeric") => Type::builtin("numeric"),
                _ if arg(1).is("int8") => Type::builtin("int8"),
                _ => Type::builtin("int4"),
            },
            false,
        ),
        "generate_subscripts" => one(Type::builtin("int4"), false),
        "regexp_matches" => one(Type::Array(Box::new(text())), false),
        "regexp_split_to_table" | "string_to_table" | "json_object_keys" | "jsonb_object_keys" => {
            one(text(), false)
        }
        "json_array_elements" => one(Type::builtin("json"), true).map(|c| rename(c, "value")),
        "jsonb_array_elements" | "jsonb_path_query" => {
            one(Type::builtin("jsonb"), true).map(|c| rename(c, "value"))
        }
        "json_array_elements_text" | "jsonb_array_elements_text" => {
            one(text(), true).map(|c| rename(c, "value"))
        }
        "json_each" | "jsonb_each" => {
            let value = if name == "json_each" { "json" } else { "jsonb" };
            Some(vec![
                ("key".into(), Typed { ty: text(), nullable: false }),
                ("value".into(), Typed { ty: Type::builtin(value), nullable: true }),
            ])
        }
        "json_each_text" | "jsonb_each_text" => Some(vec![
            ("key".into(), Typed { ty: text(), nullable: false }),
            ("value".into(), Typed { ty: text(), nullable: true }),
        ]),
        _ => None,
    }
}

fn rename(mut columns: Vec<(String, Typed)>, name: &str) -> Vec<(String, Typed)> {
    columns[0].0 = name.to_string();
    columns
}

/// The result of a call to a function of an extension pgc knows, which the
/// caller checked that the schema creates.
pub(crate) fn extension_call(name: &str, args: &[Typed]) -> Option<Typed> {
    let any_null = args.iter().any(|a| a.nullable);
    let strict = |ty: Type| Some(Typed { ty, nullable: any_null });
    let not_null = |ty: Type| Some(Typed { ty, nullable: false });
    let text = || Type::builtin("text");
    let text_array = || Type::Array(Box::new(Type::builtin("text")));
    match name {
        // pgcrypto
        "digest"
        | "hmac"
        | "encrypt"
        | "decrypt"
        | "encrypt_iv"
        | "decrypt_iv"
        | "pgp_sym_encrypt"
        | "pgp_sym_encrypt_bytea"
        | "pgp_sym_decrypt_bytea"
        | "pgp_pub_encrypt"
        | "pgp_pub_encrypt_bytea"
        | "pgp_pub_decrypt_bytea"
        | "dearmor"
        | "gen_random_bytes" => strict(Type::builtin("bytea")),
        "crypt" | "gen_salt" | "pgp_sym_decrypt" | "pgp_pub_decrypt" | "armor" => strict(text()),
        // uuid-ossp
        "uuid_generate_v1" | "uuid_generate_v1mc" | "uuid_generate_v4" | "uuid_nil" | "uuid_ns_dns"
        | "uuid_ns_url" | "uuid_ns_oid" | "uuid_ns_x500" => not_null(Type::builtin("uuid")),
        "uuid_generate_v3" | "uuid_generate_v5" => strict(Type::builtin("uuid")),
        // ltree
        "subltree" | "subpath" | "text2ltree" | "lca" => strict(Type::Extension("ltree".into())),
        "nlevel" | "index" => strict(Type::builtin("int4")),
        "ltree2text" => strict(text()),
        // hstore
        "hstore" | "slice" | "delete" => strict(Type::Extension("hstore".into())),
        "akeys" | "avals" | "hstore_to_array" | "hstore_to_matrix" => strict(text_array()),
        "hstore_to_json" => strict(Type::builtin("json")),
        "hstore_to_jsonb" => strict(Type::builtin("jsonb")),
        "exist" | "defined" => strict(Type::builtin("bool")),
        // pg_trgm
        "similarity" | "word_similarity" | "strict_word_similarity" | "show_limit" | "set_limit" => {
            strict(Type::builtin("float4"))
        }
        "show_trgm" => strict(text_array()),
        _ => None,
    }
}

/// The types of the arguments of an extension's function, for parameters
/// passed to it: `crypt(@password, ...)` makes `@password` text.
/// The parameter types of the built-in functions whose arguments are often
/// parameters, which take their type from them.
pub(crate) fn builtin_params(name: &str) -> Option<Vec<Type>> {
    match name {
        // The channel, and the payload.
        "pg_notify" => Some(vec![Type::builtin("text"), Type::builtin("text")]),
        _ => None,
    }
}

pub(crate) fn extension_params(name: &str) -> Vec<Type> {
    let b = Type::builtin;
    let ext = |name: &str| Type::Extension(name.into());
    let text_array = || Type::Array(Box::new(b("text")));
    match name {
        "crypt" | "hmac" | "digest" => vec![b("text"), b("text"), b("text")],
        "gen_salt" => vec![b("text"), b("int4")],
        "gen_random_bytes" => vec![b("int4")],
        "pgp_sym_encrypt" => vec![b("text"), b("text"), b("text")],
        "pgp_sym_decrypt" => vec![b("bytea"), b("text"), b("text")],
        "pgp_pub_encrypt" => vec![b("text"), b("bytea"), b("text")],
        "pgp_pub_decrypt" => vec![b("bytea"), b("bytea"), b("text"), b("text")],
        "pgp_sym_encrypt_bytea" | "pgp_sym_decrypt_bytea" => vec![b("bytea"), b("text"), b("text")],
        "pgp_pub_encrypt_bytea" | "pgp_pub_decrypt_bytea" => {
            vec![b("bytea"), b("bytea"), b("text"), b("text")]
        }
        "encrypt" | "decrypt" => vec![b("bytea"), b("bytea"), b("text")],
        "encrypt_iv" | "decrypt_iv" => vec![b("bytea"), b("bytea"), b("bytea"), b("text")],
        "armor" => vec![b("bytea")],
        "dearmor" => vec![b("text")],
        "uuid_generate_v3" | "uuid_generate_v5" => vec![b("uuid"), b("text")],
        "subltree" | "subpath" => vec![ext("ltree"), b("int4"), b("int4")],
        "nlevel" | "ltree2text" => vec![ext("ltree")],
        "index" => vec![ext("ltree"), ext("ltree"), b("int4")],
        "text2ltree" => vec![b("text")],
        "lca" => vec![ext("ltree"); 8],
        "hstore" => vec![b("text"), b("text")],
        "slice" => vec![ext("hstore"), text_array()],
        "delete" | "exist" | "defined" => vec![ext("hstore"), b("text")],
        "akeys" | "avals" | "hstore_to_array" | "hstore_to_matrix" | "hstore_to_json" | "hstore_to_jsonb" => {
            vec![ext("hstore")]
        }
        "similarity" | "word_similarity" | "strict_word_similarity" => vec![b("text"), b("text")],
        "show_trgm" => vec![b("text")],
        "set_limit" => vec![b("float4")],
        _ => vec![],
    }
}
