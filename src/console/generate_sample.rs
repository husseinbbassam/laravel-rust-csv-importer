use std::io::{BufWriter, Write};
use std::path::PathBuf;

use laravel::console::{Console, command};
use laravel::task;

use crate::catalogue::barcode;

/// Write a large supplier file with invented products, about 2% of them invalid.
#[command("sample:generate")]
pub async fn generate_sample(
    /// Where to write the file.
    path: PathBuf,
    /// How many rows to write.
    #[arg(long, default_value_t = 100_000)]
    rows: u32,
    console: &mut Console,
) -> laravel::Result<()> {
    let shown = path.display().to_string();

    task::spawn_blocking(move || write_sample(BufWriter::new(std::fs::File::create(path)?), rows)).await??;
    console.success(format!("Wrote {rows} rows to {shown}."));

    Ok(())
}

/// The same number of rows always gives the same file, so measurements can be repeated.
fn write_sample(mut output: impl Write, rows: u32) -> std::io::Result<()> {
    const PRODUCTS: [&str; 6] = [
        "Mug",
        "Desk lamp",
        "Notebook",
        "Water bottle",
        "Backpack",
        "Phone stand",
    ];
    const COLOURS: [&str; 5] = ["black", "white", "green", "blue", "red"];

    writeln!(output, "sku;name;price;currency;stock;barcode")?;

    for n in 1..=rows {
        let mixed = n.wrapping_mul(2_654_435_761);
        let product = PRODUCTS[(mixed >> 8) as usize % PRODUCTS.len()];
        let colour = COLOURS[(mixed >> 16) as usize % COLOURS.len()];
        let (euros, cents) = (mixed % 1_999 + 1, (mixed >> 5) % 100);
        let price = match euros {
            1_000.. => format!("{}.{:03},{cents:02}", euros / 1_000, euros % 1_000),
            _ => format!("{euros},{cents:02}"),
        };
        let price = if n % 100 == 17 { "1.500".to_owned() } else { price };
        let body = format!("200{n:09}");
        let check = barcode::check_digit(&body);
        let check = if n % 100 == 58 { (check + 1) % 10 } else { check };

        writeln!(
            output,
            "SKU-{n:08};{product}, {colour};{price};EUR;{};{body}{check}",
            mixed % 500
        )?;
    }

    output.flush()
}
