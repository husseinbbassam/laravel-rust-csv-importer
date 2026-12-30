use std::borrow::Cow;
use std::io::Write;

use super::row::COLUMNS;

/// Writes rejected rows as CSV that is safe to open in a spreadsheet.
pub struct Report<W: Write> {
    csv: csv::Writer<W>,
}

impl<W: Write> Report<W> {
    pub fn new(output: W) -> csv::Result<Self> {
        let mut csv = csv::Writer::from_writer(output);
        csv.write_record(["line", "reasons"].iter().chain(&COLUMNS))?;

        Ok(Self { csv })
    }

    pub fn reject(&mut self, line: u64, reasons: &str, cells: &[String; COLUMNS.len()]) -> csv::Result<()> {
        self.csv.write_field(line.to_string())?;
        self.csv.write_field(neutralise(reasons).as_ref())?;
        for cell in cells {
            self.csv.write_field(neutralise(cell).as_ref())?;
        }

        self.csv.write_record(None::<&[u8]>)
    }

    pub fn finish(mut self) -> std::io::Result<()> {
        self.csv.flush()
    }
}

/// A spreadsheet runs a cell that starts with one of these as a formula, so make it plain text with a leading quote.
fn neutralise(cell: &str) -> Cow<'_, str> {
    if cell
        .trim_start_matches(' ')
        .starts_with(['=', '+', '-', '@', '\t', '\r', '\n', '＝', '＋', '－', '＠'])
    {
        Cow::Owned(format!("'{cell}"))
    } else {
        Cow::Borrowed(cell)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_neutralises_formulas_and_leaves_other_cells_alone() {
        let mut output = Vec::new();
        let mut report = Report::new(&mut output).unwrap();
        let cells = ["=1+1", " @SUM(A1)", "-5", "EUR", "a\"b", ""].map(str::to_owned);
        report.reject(3, "price must be greater than zero", &cells).unwrap();
        report.finish().unwrap();

        assert_eq!(
            String::from_utf8(output).unwrap(),
            "line,reasons,sku,name,price,currency,stock,barcode\n\
             3,price must be greater than zero,'=1+1,' @SUM(A1),'-5,EUR,\"a\"\"b\",\n"
        );
    }
}
