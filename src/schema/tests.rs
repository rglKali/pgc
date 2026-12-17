use super::builtin_types::BUILTIN_TYPES;
use super::render::display_type;
use super::*;

/// Every built-in type, printed as the renderer prints it, reads back as
/// the same type.
#[test]
fn builtin_types_print_unambiguously() {
    for name in BUILTIN_TYPES {
        let data_type = DataType {
            name: names::object_name(&QualifiedName::new("pg_catalog", *name)),
            modifiers: vec![],
            interval_fields: None,
            array_dims: vec![],
            setof: false,
            column_type: false,
        };
        let sql = format!("CREATE DOMAIN d AS {}", display_type(&data_type));
        let mut catalog = Catalog::new();
        for statement in crate::parse(&sql).unwrap() {
            catalog.apply(&statement).unwrap();
        }
        let TypeKind::Domain(domain) = &catalog.schemas["public"].types["d"].kind else { unreachable!() };
        assert_eq!(domain.data_type, data_type, "{sql}");
    }
}
