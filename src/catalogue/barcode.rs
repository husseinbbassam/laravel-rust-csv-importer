use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BarcodeError {
    #[error("barcode was rounded by a spreadsheet; export the column as text")]
    SpreadsheetRounding,
    #[error("barcode must have 8, 12, 13 or 14 digits")]
    Format,
    #[error("barcode check digit is wrong")]
    CheckDigit,
}

/// Check a GTIN-8, UPC-A, EAN-13 or GTIN-14.
pub fn check(barcode: &str) -> Result<(), BarcodeError> {
    if barcode.contains(['e', 'E']) && barcode.contains('+') {
        return Err(BarcodeError::SpreadsheetRounding);
    }
    if !matches!(barcode.len(), 8 | 12 | 13 | 14) || !barcode.bytes().all(|b| b.is_ascii_digit()) {
        return Err(BarcodeError::Format);
    }

    let (body, check) = barcode.split_at(barcode.len() - 1);

    if check.bytes().next() == Some(b'0' + check_digit(body)) {
        Ok(())
    } else {
        Err(BarcodeError::CheckDigit)
    }
}

/// Counting from the right, digits weigh 3, 1, 3, 1... and the check digit rounds the sum up to a multiple of ten.
pub fn check_digit(body: &str) -> u8 {
    let sum: u32 = body
        .bytes()
        .rev()
        .enumerate()
        .map(|(index, digit)| u32::from(digit - b'0') * if index % 2 == 0 { 3 } else { 1 })
        .sum();

    ((10 - sum % 10) % 10) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_accepts_every_gtin_length() {
        for barcode in ["96385074", "036000291452", "4006381333931", "10012345678902"] {
            assert_eq!(check(barcode), Ok(()), "{barcode}");
        }
    }

    #[test]
    fn it_explains_what_is_wrong() {
        assert_eq!(check("4006381333932"), Err(BarcodeError::CheckDigit));
        assert_eq!(check("12345"), Err(BarcodeError::Format));
        assert_eq!(check("40063813339３1"), Err(BarcodeError::Format));
        assert_eq!(check("4,00638E+12"), Err(BarcodeError::SpreadsheetRounding));
    }
}
