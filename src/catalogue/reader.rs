//! A streaming CSV reader that holds one line at a time.
//!
//! A record may not span lines. That keeps line numbers exact, and means one missing quote costs one row instead of
//! swallowing the rest of the file into a single huge cell.

use std::io::{self, BufRead};

use csv_core::ReadRecordResult;
use thiserror::Error;

use super::row::{COLUMNS, RawRow};

const MAX_LINE_BYTES: usize = 64 * 1024;
const MAX_CELLS: usize = 256;

#[derive(Debug, Error)]
pub enum OpenError {
    #[error("The file is empty.")]
    Empty,
    #[error("The first line is not a readable CSV header.")]
    Header,
    #[error("The header is missing these columns: {0}.")]
    MissingColumns(String),
    #[error("The header names the column {0} more than once.")]
    DuplicateColumn(&'static str),
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    Row(RawRow),
    /// The line could not be split into cells.
    Malformed {
        line: u64,
        reason: String,
    },
}

pub struct Reader<R> {
    input: R,
    parser: LineParser,
    line: u64,
    buffer: Vec<u8>,
    width: usize,
    positions: [usize; COLUMNS.len()],
}

impl<R: BufRead> Reader<R> {
    /// Read the header, which decides the delimiter (`,`, `;` or tab) and where each column is.
    pub fn open(mut input: R) -> Result<Self, OpenError> {
        let mut buffer = Vec::new();
        let mut line = 0;

        match read_line(&mut input, &mut buffer, &mut line)? {
            None => return Err(OpenError::Empty),
            Some(false) => return Err(OpenError::Header),
            Some(true) => {}
        }

        let count = |delimiter: u8| buffer.iter().filter(|byte| **byte == delimiter).count();
        let delimiter = (*b",;\t").into_iter().rev().max_by_key(|d| count(*d)).unwrap_or(b',');

        let mut parser = LineParser::new(delimiter);
        let header: Vec<String> = parser
            .parse(&mut buffer)
            .map_err(|_| OpenError::Header)?
            .iter()
            .map(|cell| cell.trim().to_lowercase())
            .collect();

        let missing: Vec<&str> = COLUMNS.into_iter().filter(|c| !header.iter().any(|h| h == c)).collect();
        if !missing.is_empty() {
            return Err(OpenError::MissingColumns(missing.join(", ")));
        }

        let mut positions = [0; COLUMNS.len()];
        for (position, column) in positions.iter_mut().zip(COLUMNS) {
            let mut matches = header.iter().enumerate().filter(|(_, name)| *name == column);
            *position = matches.next().map_or(0, |(index, _)| index);

            if matches.next().is_some() {
                return Err(OpenError::DuplicateColumn(column));
            }
        }

        Ok(Self {
            input,
            parser,
            line,
            buffer,
            width: header.len(),
            positions,
        })
    }

    /// The next line that is not blank, or `None` at the end of the file.
    pub fn next_line(&mut self) -> io::Result<Option<Line>> {
        let Some(complete) = read_line(&mut self.input, &mut self.buffer, &mut self.line)? else {
            return Ok(None);
        };
        let line = self.line;
        let malformed = |reason: String| Ok(Some(Line::Malformed { line, reason }));

        if !complete {
            return malformed(format!("line is longer than {} KB", MAX_LINE_BYTES / 1024));
        }

        match self.parser.parse(&mut self.buffer) {
            Err(reason) => malformed(reason.to_owned()),
            Ok(cells) if cells.len() != self.width => {
                malformed(format!("expected {} columns but found {}", self.width, cells.len()))
            }
            Ok(cells) => Ok(Some(Line::Row(RawRow {
                line,
                cells: self.positions.map(|index| cells[index].to_owned()),
            }))),
        }
    }
}

/// Read the next line that is not blank into `buffer`, without its line ending. `Some(false)` means it was too long;
/// the rest of it is skipped, never held.
fn read_line(input: &mut impl BufRead, buffer: &mut Vec<u8>, line: &mut u64) -> io::Result<Option<bool>> {
    loop {
        buffer.clear();
        let mut complete = true;
        let mut read_any = false;

        loop {
            let available = input.fill_buf()?;
            if available.is_empty() {
                break;
            }
            read_any = true;

            let newline = available.iter().position(|byte| *byte == b'\n');
            let end = newline.unwrap_or(available.len());

            if buffer.len() + end > MAX_LINE_BYTES {
                complete = false;
            } else {
                buffer.extend_from_slice(&available[..end]);
            }

            input.consume(newline.map_or(end, |position| position + 1));
            if newline.is_some() {
                break;
            }
        }

        if !read_any {
            return Ok(None);
        }
        *line += 1;

        if buffer.last() == Some(&b'\r') {
            buffer.pop();
        }
        if !complete || !buffer.is_empty() {
            return Ok(Some(complete));
        }
    }
}

struct LineParser {
    parser: csv_core::Reader,
    output: Vec<u8>,
    ends: [usize; MAX_CELLS],
}

impl LineParser {
    fn new(delimiter: u8) -> Self {
        Self {
            parser: csv_core::ReaderBuilder::new().delimiter(delimiter).build(),
            output: vec![0; MAX_LINE_BYTES + 1],
            ends: [0; MAX_CELLS],
        }
    }

    fn parse(&mut self, line: &mut Vec<u8>) -> Result<Vec<&str>, &'static str> {
        line.push(b'\n');
        self.parser.reset();

        let (result, read, _, cells) = self.parser.read_record(line, &mut self.output, &mut self.ends);

        match result {
            ReadRecordResult::Record if read == line.len() => {}
            ReadRecordResult::Record => return Err("line has a stray line break"),
            // The line ending was taken as part of a quoted cell.
            ReadRecordResult::InputEmpty => return Err("line has a quote that is never closed"),
            _ => return Err("line has too many columns"),
        }

        let mut start = 0;
        self.ends[..cells]
            .iter()
            .map(|end| {
                let cell = std::str::from_utf8(&self.output[start..*end]);
                start = *end;
                cell.map_err(|_| "line is not valid UTF-8")
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str = "sku,name,price,currency,stock,barcode\n";

    fn read(input: &[u8]) -> Vec<Line> {
        // A tiny buffer makes lines cross buffer boundaries.
        let mut reader = Reader::open(io::BufReader::with_capacity(7, input)).unwrap();
        std::iter::from_fn(|| reader.next_line().unwrap()).collect()
    }

    fn malformed(line: u64, reason: &str) -> Line {
        Line::Malformed {
            line,
            reason: reason.to_owned(),
        }
    }

    fn row(line: u64, cells: [&str; 6]) -> Line {
        Line::Row(RawRow {
            line,
            cells: cells.map(str::to_owned),
        })
    }

    #[test]
    fn it_reads_quotes_blank_lines_and_a_missing_final_newline() {
        let lines = read(format!("{HEADER}\r\nA,\"Tea, \"\"green\"\"\",1,EUR,2,\r\n\nB,Mug,3,EUR,4,").as_bytes());

        assert_eq!(
            lines,
            [
                row(3, ["A", "Tea, \"green\"", "1", "EUR", "2", ""]),
                row(5, ["B", "Mug", "3", "EUR", "4", ""])
            ]
        );
    }

    #[test]
    fn it_finds_the_delimiter_and_columns_from_the_header() {
        let lines = read("\u{feff}Stock;Price;SKU;Name;Currency;Barcode;Notes\n5;1.234,56;A;Tea;EUR;;x\n".as_bytes());

        assert_eq!(lines, [row(2, ["A", "Tea", "1.234,56", "EUR", "5", ""])]);
    }

    #[test]
    fn one_bad_line_does_not_affect_the_next() {
        let long = "x".repeat(MAX_LINE_BYTES + 1);
        let mut input = format!("{HEADER}A,\"Tea,1,EUR,2,\nA,Tea\n{long}\nA,\rTea,1,EUR,2,\n").into_bytes();
        input.extend(b"A,T\xe9,1,EUR,2,\nB,Mug,3,EUR,4,\n");

        assert_eq!(
            read(&input),
            [
                malformed(2, "line has a quote that is never closed"),
                malformed(3, "expected 6 columns but found 2"),
                malformed(4, "line is longer than 64 KB"),
                malformed(5, "line has a stray line break"),
                malformed(6, "line is not valid UTF-8"),
                row(7, ["B", "Mug", "3", "EUR", "4", ""]),
            ]
        );
    }

    #[test]
    fn it_refuses_a_file_without_a_usable_header() {
        let open = |input: &str| Reader::open(input.as_bytes()).err().unwrap().to_string();

        assert_eq!(open("\n\n"), "The file is empty.");
        assert_eq!(
            open("sku;name;price\n"),
            "The header is missing these columns: currency, stock, barcode."
        );
        assert_eq!(
            open("sku,sku,name,price,currency,stock,barcode\n"),
            "The header names the column sku more than once."
        );
        assert_eq!(open("\"sku,name\n"), "The first line is not a readable CSV header.");
    }
}
