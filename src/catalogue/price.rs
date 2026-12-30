//! Turns the decimal formats found in supplier files into one exact form, without floating point.

use thiserror::Error;

const MAX_INTEGER_DIGITS: usize = 10;
const MAX_DECIMALS: usize = 4;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PriceError {
    #[error("price is missing")]
    Missing,
    #[error("price is not a number")]
    NotANumber,
    #[error("price must be greater than zero")]
    NotPositive,
    #[error("price is ambiguous: it could be thousands or decimals, so write it with two decimals")]
    Ambiguous,
    #[error("price has misplaced thousands separators")]
    BadGrouping,
    #[error("price has more than {MAX_DECIMALS} decimals")]
    TooManyDecimals,
    #[error("price is too large")]
    TooLarge,
}

/// Normalise a price to digits, a point and at least two decimals: `1.234,56` becomes `1234.56`.
///
/// A value such as `1.234` is refused rather than guessed, because guessing wrong changes the price a thousandfold.
pub fn normalise(input: &str) -> Result<String, PriceError> {
    let input = input.trim();

    if input.is_empty() {
        return Err(PriceError::Missing);
    }
    if let Some(rest) = input.strip_prefix('-') {
        let numeric = rest.starts_with(|c: char| c.is_ascii_digit());
        return Err(if numeric {
            PriceError::NotPositive
        } else {
            PriceError::NotANumber
        });
    }
    if !input.starts_with(|c: char| c.is_ascii_digit()) || !input.ends_with(|c: char| c.is_ascii_digit()) {
        return Err(PriceError::NotANumber);
    }
    if !input
        .chars()
        .all(|c| c.is_ascii_digit() || c == '.' || c == ',' || is_spacer(c))
    {
        return Err(PriceError::NotANumber);
    }

    let (integer, fraction) = split_decimals(input)?;
    let integer = remove_grouping(integer)?;
    let integer = integer.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');

    if !fraction.chars().all(|c| c.is_ascii_digit()) {
        return Err(PriceError::BadGrouping);
    }
    if integer.is_empty() && fraction.is_empty() {
        return Err(PriceError::NotPositive);
    }
    if integer.len() > MAX_INTEGER_DIGITS {
        return Err(PriceError::TooLarge);
    }
    if fraction.len() > MAX_DECIMALS {
        return Err(PriceError::TooManyDecimals);
    }

    let integer = if integer.is_empty() { "0" } else { integer };

    Ok(format!("{integer}.{fraction:0<2}"))
}

fn split_decimals(input: &str) -> Result<(&str, &str), PriceError> {
    let last_point = input.rfind('.');
    let last_comma = input.rfind(',');

    let position = match (last_point, last_comma) {
        (None, None) => return Ok((input, "")),
        // With both present, the last one marks the decimals.
        (Some(point), Some(comma)) => point.max(comma),
        (Some(position), None) | (None, Some(position)) => {
            let separator = &input[position..=position];

            if input.matches(separator).count() > 1 {
                return Ok((input, ""));
            }

            let (integer, fraction) = (&input[..position], &input[position + 1..]);
            let could_be_thousands = fraction.len() == 3
                && integer.len() <= 3
                && !integer.starts_with('0')
                && integer.chars().all(|c| c.is_ascii_digit());

            if could_be_thousands {
                return Err(PriceError::Ambiguous);
            }

            position
        }
    };

    Ok((&input[..position], &input[position + 1..]))
}

fn remove_grouping(integer: &str) -> Result<String, PriceError> {
    let Some(separator) = integer.chars().find(|c| !c.is_ascii_digit()) else {
        return Ok(integer.to_owned());
    };

    let mut groups = integer.split(separator);
    let first = groups.next().unwrap_or_default();
    let is_group = |group: &str| group.len() == 3 && group.chars().all(|c| c.is_ascii_digit());

    if first.is_empty() || first.len() > 3 || !groups.all(is_group) {
        return Err(PriceError::BadGrouping);
    }

    Ok(integer.chars().filter(char::is_ascii_digit).collect())
}

/// Spaces (plain, no-break, narrow no-break) and Swiss apostrophes only ever separate thousands.
fn is_spacer(c: char) -> bool {
    matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '\'' | '\u{2019}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_normalises_common_formats() {
        for (input, expected) in [
            ("1.234,56", "1234.56"),
            ("1,234.56", "1234.56"),
            ("1 234,56", "1234.56"),
            ("1\u{a0}234,56", "1234.56"),
            ("1'234.50", "1234.50"),
            ("1.234.567", "1234567.00"),
            ("1.234.567,8", "1234567.80"),
            ("19,9", "19.90"),
            ("19.99", "19.99"),
            ("0,125", "0.125"),
            ("1234.567", "1234.567"),
            ("007", "7.00"),
            (" 5 ", "5.00"),
            ("0.0001", "0.0001"),
            ("9999999999.9999", "9999999999.9999"),
            ("1.50000", "1.50"),
        ] {
            assert_eq!(normalise(input).as_deref(), Ok(expected), "{input}");
        }
    }

    #[test]
    fn it_refuses_to_guess_between_thousands_and_decimals() {
        assert_eq!(normalise("1.234"), Err(PriceError::Ambiguous));
        assert_eq!(normalise("12,500"), Err(PriceError::Ambiguous));
    }

    #[test]
    fn it_rejects_what_is_not_a_positive_price() {
        for (input, expected) in [
            ("", PriceError::Missing),
            ("free", PriceError::NotANumber),
            ("1e3", PriceError::NotANumber),
            ("€5", PriceError::NotANumber),
            ("12,", PriceError::NotANumber),
            (",50", PriceError::NotANumber),
            ("--5", PriceError::NotANumber),
            ("-5", PriceError::NotPositive),
            ("0,00", PriceError::NotPositive),
            ("1.23.456", PriceError::BadGrouping),
            ("1.234.56,00", PriceError::BadGrouping),
            ("1,234 567.00", PriceError::BadGrouping),
            ("1.234,56.7", PriceError::BadGrouping),
            ("1234,5 6", PriceError::BadGrouping),
            ("0.00001", PriceError::TooManyDecimals),
            ("12345678901", PriceError::TooLarge),
        ] {
            assert_eq!(normalise(input), Err(expected), "{input}");
        }
    }
}
