/// Quote a MySQL identifier with backticks, doubling embedded backticks.
pub fn quote_mysql_identifier(identifier: &str) -> String {
    format!("`{}`", identifier.replace('`', "``"))
}

#[cfg(test)]
mod tests {
    use super::quote_mysql_identifier;

    #[test]
    fn quotes_plain_and_embedded_backticks() {
        assert_eq!(quote_mysql_identifier("orders"), "`orders`");
        assert_eq!(quote_mysql_identifier("order`lines"), "`order``lines`");
    }
}
