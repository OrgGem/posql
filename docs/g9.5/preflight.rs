//! Offline parser and format-4 control. See acceptance.md. No network or TDS.
use posql_catalog::CatalogSnapshot;
use posql_compiler::compile_catalog;
use sqlparser::{
    ast::Statement,
    dialect::MsSqlDialect,
    parser::Parser,
    tokenizer::{Token, Tokenizer},
};

fn main() {
    let lab = include_str!("../../crates/posql-catalog/src/lab-v4.toml");
    let extra = include_str!("shipment.toml");
    let catalog = CatalogSnapshot::parse(&format!("{lab}\n{extra}")).unwrap();
    assert_eq!((catalog.format(), catalog.tables().len()), (4, 7));
    let bind = [("@n".to_owned(), Some(104))];
    let flat = "SELECT s.Id FROM dbo.Shipments AS s WHERE s.OrderId = @n";
    compile_catalog(&catalog, flat, &bind).expect("format 4 must see the added table");
    let ef = include_str!("linq.md")
        .split("```sql\n")
        .skip(1)
        .map(|s| s.split_once("\n```").unwrap().0);
    let ctes = include_str!("cte.sql").trim().split("\n\n");
    let mut codes = vec![];
    for block in ef.chain(ctes) {
        let (label, query) = block.split_once('\n').unwrap();
        let code = label
            .strip_prefix("-- ")
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap();
        codes.push(code);
        let tokens = Tokenizer::new(&MsSqlDialect {}, query)
            .tokenize_with_location()
            .unwrap();
        let count = tokens
            .iter()
            .filter(|t| !matches!(t.token, Token::Whitespace(_)))
            .count();
        assert!(query.len() <= 8192 && count <= 256);
        let statements = Parser::new(&MsSqlDialect {})
            .with_recursion_limit(16)
            .with_tokens_with_locations(tokens)
            .parse_statements()
            .unwrap();
        assert!(matches!(statements.as_slice(), [Statement::Query(_)]));
        let reason =
            compile_catalog(&catalog, query, &bind).expect_err("unexpected format 4 extension");
        assert_eq!(reason, "Unsupported SELECT feature");
        println!("{code} {count} tokens, parsed, rejected on format 4");
    }
    assert_eq!(
        codes,
        [
            "R27", "R28", "R29", "R30", "R31", "R32", "R33", "R34", "T1", "T2"
        ]
    );
}
