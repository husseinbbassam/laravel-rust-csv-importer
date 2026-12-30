use laravel::numeric::Decimal;

use super::{barcode, price};

pub const COLUMNS: [&str; 6] = ["sku", "name", "price", "currency", "stock", "barcode"];

/// The currencies this shop accepts (ISO 4217 codes).
const CURRENCIES: [&str; 14] = [
    "EUR", "USD", "GBP", "CHF", "PLN", "CZK", "HUF", "RON", "SEK", "NOK", "DKK", "RSD", "BAM", "TRY",
];

/// One line of the file, with its cells in the order of [`COLUMNS`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawRow {
    pub line: u64,
    pub cells: [String; COLUMNS.len()],
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProductRow {
    pub sku: String,
    pub name: String,
    pub price: Decimal,
    pub currency: String,
    pub stock: i32,
    pub barcode: Option<String>,
}

/// Check every cell, so a supplier sees all of a row's problems at once.
pub fn validate(row: &RawRow) -> Result<ProductRow, Vec<String>> {
    let [sku, name, price, currency, stock, barcode] = row.cells.each_ref().map(|cell| cell.trim());
    let mut reasons = Vec::new();

    if sku.is_empty() {
        reasons.push("sku is missing".to_owned());
    } else if sku.len() > 64 || !sku.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_./".contains(&b)) {
        reasons.push("sku may only have letters, digits, - _ . / and at most 64 characters".to_owned());
    }

    if name.is_empty() {
        reasons.push("name is missing".to_owned());
    } else if name.chars().count() > 255 || name.chars().any(char::is_control) {
        reasons.push("name must be at most 255 characters without control characters".to_owned());
    }

    let price = match price::normalise(price) {
        Ok(price) => price.parse::<Decimal>().ok(),
        Err(error) => {
            reasons.push(error.to_string());
            None
        }
    };

    let currency = currency.to_ascii_uppercase();
    if currency.is_empty() {
        reasons.push("currency is missing".to_owned());
    } else if !CURRENCIES.contains(&currency.as_str()) {
        reasons.push("currency is not supported".to_owned());
    }

    // `parse` alone would also accept "+5".
    let stock = Some(stock)
        .filter(|stock| stock.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|s| s.parse().ok());
    if stock.is_none() {
        reasons.push("stock must be a whole number from 0 to 2147483647".to_owned());
    }

    if !barcode.is_empty()
        && let Err(error) = barcode::check(barcode)
    {
        reasons.push(error.to_string());
    }

    match (price, stock) {
        (Some(price), Some(stock)) if reasons.is_empty() => Ok(ProductRow {
            sku: sku.to_owned(),
            name: name.to_owned(),
            price,
            currency,
            stock,
            barcode: (!barcode.is_empty()).then(|| barcode.to_owned()),
        }),
        _ => Err(reasons),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(cells: [&str; 6]) -> RawRow {
        RawRow {
            line: 2,
            cells: cells.map(str::to_owned),
        }
    }

    #[test]
    fn it_normalises_a_valid_row() {
        let product = validate(&row([" AB-1 ", "Čaj, zeleni", "1.234,56", "eur", "7", "4006381333931"])).unwrap();

        assert_eq!(product.sku, "AB-1");
        assert_eq!(product.price, "1234.56".parse().unwrap());
        assert_eq!(product.currency, "EUR");
        assert_eq!(product.stock, 7);
        assert_eq!(product.barcode.as_deref(), Some("4006381333931"));
    }

    #[test]
    fn a_barcode_is_optional() {
        assert_eq!(
            validate(&row(["A", "Tea", "2,50", "EUR", "0", ""])).unwrap().barcode,
            None
        );
    }

    #[test]
    fn it_reports_every_problem_in_a_row() {
        let reasons = validate(&row(["", "", "1.234", "XXX", "-1", "123"])).unwrap_err();

        assert_eq!(reasons.len(), 6, "{reasons:?}");
    }

    #[test]
    fn stock_must_be_a_plain_whole_number() {
        for stock in ["", "+5", "1.5", "2147483648", "many"] {
            assert!(
                validate(&row(["A", "Tea", "2,50", "EUR", stock, ""])).is_err(),
                "{stock}"
            );
        }
    }
}
