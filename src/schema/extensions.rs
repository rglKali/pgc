//! The extensions pgc knows: the types and functions each one adds, so that
//! a schema that creates one can use them, and queries get their types.
//!
//! The list is short on purpose: the extensions whose types and functions
//! appear in schemas and queries. Others are kept as written, with a note:
//! their types are passed as text, and their functions need a cast.

pub struct KnownExtension {
    pub name: &'static str,
    /// The types it adds.
    pub types: &'static [&'static str],
    /// The functions it adds that queries call; their result types are in
    /// `query::functions`.
    pub functions: &'static [&'static str],
    /// The operator classes it adds, for indexes.
    pub opclasses: &'static [&'static str],
}

pub const KNOWN: &[KnownExtension] = &[
    // Every database has it: the language of functions and triggers.
    KnownExtension { name: "plpgsql", types: &[], functions: &[], opclasses: &[] },
    KnownExtension {
        name: "pgcrypto",
        types: &[],
        functions: &[
            "digest",
            "hmac",
            "crypt",
            "gen_salt",
            "gen_random_bytes",
            "encrypt",
            "decrypt",
            "encrypt_iv",
            "decrypt_iv",
            "pgp_sym_encrypt",
            "pgp_sym_decrypt",
            "pgp_sym_encrypt_bytea",
            "pgp_sym_decrypt_bytea",
            "pgp_pub_encrypt",
            "pgp_pub_decrypt",
            "pgp_pub_encrypt_bytea",
            "pgp_pub_decrypt_bytea",
            "armor",
            "dearmor",
        ],
        opclasses: &[],
    },
    KnownExtension {
        name: "uuid-ossp",
        types: &[],
        functions: &[
            "uuid_generate_v1",
            "uuid_generate_v1mc",
            "uuid_generate_v3",
            "uuid_generate_v4",
            "uuid_generate_v5",
            "uuid_nil",
            "uuid_ns_dns",
            "uuid_ns_url",
            "uuid_ns_oid",
            "uuid_ns_x500",
        ],
        opclasses: &[],
    },
    KnownExtension {
        name: "citext",
        types: &["citext"],
        functions: &[],
        opclasses: &["citext_ops", "citext_pattern_ops"],
    },
    KnownExtension {
        name: "ltree",
        types: &["ltree", "lquery", "ltxtquery"],
        functions: &["subltree", "subpath", "nlevel", "index", "text2ltree", "ltree2text", "lca"],
        opclasses: &["gist_ltree_ops", "gist__ltree_ops", "ltree_ops"],
    },
    KnownExtension {
        name: "hstore",
        types: &["hstore"],
        functions: &[
            "hstore",
            "akeys",
            "avals",
            "hstore_to_array",
            "hstore_to_matrix",
            "hstore_to_json",
            "hstore_to_jsonb",
            "slice",
            "exist",
            "defined",
            "delete",
        ],
        opclasses: &["gist_hstore_ops", "gin_hstore_ops", "btree_hstore_ops", "hash_hstore_ops"],
    },
    KnownExtension {
        name: "pg_trgm",
        types: &[],
        functions: &[
            "similarity",
            "word_similarity",
            "strict_word_similarity",
            "show_trgm",
            "show_limit",
            "set_limit",
        ],
        opclasses: &["gin_trgm_ops", "gist_trgm_ops"],
    },
];

pub fn known(name: &str) -> Option<&'static KnownExtension> {
    KNOWN.iter().find(|e| e.name == name)
}

/// The known extension that adds a type of this name.
pub fn with_type(name: &str) -> Option<&'static KnownExtension> {
    KNOWN.iter().find(|e| e.types.contains(&name))
}

/// The known extension that adds a function of this name.
pub fn with_function(name: &str) -> Option<&'static KnownExtension> {
    KNOWN.iter().find(|e| e.functions.contains(&name))
}

/// The known extension that adds an operator class of this name.
pub fn with_opclass(name: &str) -> Option<&'static KnownExtension> {
    KNOWN.iter().find(|e| e.opclasses.contains(&name))
}

/// `create extension` as a person would write it, quoting names such as
/// `uuid-ossp`.
pub fn create_statement(name: &str) -> String {
    if name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
        format!("create extension {name};")
    } else {
        format!("create extension \"{name}\";")
    }
}
