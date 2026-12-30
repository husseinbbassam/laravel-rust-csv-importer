# Laravel Rust CSV importer

Imports supplier product and price files into PostgreSQL. It checks every row, understands formats such as `1.234,56`,
and gives you a report of the rows it refused, with line numbers and reasons.

It is one Rust application built with [Laravel Rust](https://laravel.com/rust), Laravel's official Rust framework. There
is no PHP in it.

> **The framework is in beta.** This project pins `laravel-rust` to exactly 0.7.0 and commits `Cargo.lock`. Releases
> before 1.0 may contain breaking changes, so read the framework's upgrade guide before raising the version.

## The problem

Suppliers send price lists as CSV, each in its own style: commas or semicolons, `1,234.56` or `1.234,56`, barcodes
damaged by a spreadsheet. Files can be large, some rows are always wrong, and people upload the same file twice. An
importer has to keep the good rows, explain the bad ones, and never corrupt a price.

## How it works

```mermaid
flowchart LR
    U[Browser or API client] -->|upload| W[Web server]
    W -->|store file| S[(Storage volume)]
    W -->|import row + job, one transaction| P[(PostgreSQL)]
    P -->|database queue| Q[Queue worker]
    S -->|one line at a time| Q
    Q -->|upsert 1,000 products per batch| P
    Q -->|rejected rows| S
```

## Quick start

You need Docker. The first build compiles the whole framework, so it takes a while.

```sh
docker compose up --build
```

If the machine is short of memory, set `CARGO_BUILD_JOBS=1` first. It compiles one crate at a time instead of two.

Open <http://localhost:18573> and upload [`samples/products.csv`](samples/products.csv), or use the API:

```sh
curl -F supplier=acme -F file=@samples/products.csv http://localhost:18573/api/imports
curl http://localhost:18573/api/imports/1
curl -OJ http://localhost:18573/api/imports/1/report
```

| Method and path | Purpose |
| --- | --- |
| `POST /api/imports` | Upload `file` for a `supplier`; answers `202` with a `Location` header |
| `GET /api/imports` | Import history, 20 per page |
| `GET /api/imports/{id}` | Status and counts |
| `GET /api/imports/{id}/report` | Rejected rows as CSV |

Run the tests with `docker compose run --rm --build test`.

## File format

The first line names the columns, in any order: `sku`, `name`, `price`, `currency`, `stock`, `barcode`. Other columns are
ignored. The delimiter may be a comma, a semicolon or a tab, and the text must be UTF-8.

| Column | Rule |
| --- | --- |
| `sku` | Required, up to 64 letters, digits, `-`, `_`, `.` or `/`. If a SKU repeats, the last line wins |
| `name` | Required, up to 255 characters |
| `price` | Above zero, up to 4 decimals. `1.234` alone is refused, because it could mean 1234 or 1.234 |
| `currency` | One of the codes listed in [`row.rs`](src/catalogue/row.rs) |
| `stock` | A whole number, zero or more |
| `barcode` | Optional; 8, 12, 13 or 14 digits with a correct check digit |

## Measured import

Run on 30 December 2026 through the Compose app, with PostgreSQL's normal durability settings (`fsync` on). About 2% of
the generated rows are invalid.

| File | Database work | Time in the job | Worker's peak memory |
| --- | --- | --- | --- |
| 100,000 rows | Insert | 3.2 s | 38 MB |
| 1,000,000 rows (58.6 MB) | Insert, first run | 38.8 s | 42 MB |
| 1,000,000 rows (58.6 MB) | Insert, second run | 33.6 s | 40 MB |
| 1,000,000 rows (58.6 MB) | Update, same file again | 41.1 s | 41 MB |

A file ten times larger needs almost the same memory, because the worker never holds more than a few batches. Memory is
the process's peak resident size (`VmHWM`).

The machine was a desktop with an Intel i7-12700F and 16 GB of RAM, running Docker Desktop on Windows, with about 2 GB
free. The caches were warm. These are single runs on one busy computer, so treat them as a rough guide. To repeat them:

```sh
scripts/measure-import.sh 1000000 some-new-supplier
```

## Trade-offs and limitations

- **No login.** Anyone who can reach the app can import, so Compose only listens on `127.0.0.1`. Add authentication before
  exposing it.
- **Not all-or-nothing.** Batches are saved as they are read. If an import fails for good, the batches already saved stay;
  uploading the file again is safe.
- **One worker.** The guard against an older file overwriting a newer one assumes one job runs at a time.
- **A row can't span lines.** A line break inside a quoted cell makes that row invalid.
- **Files are kept.** Uploads and reports are never cleaned up.
- **Local storage only.** The web server and the worker must share the storage volume.

The reasons behind these choices are in [`docs/design-notes.md`](docs/design-notes.md).

## License

[MIT](LICENSE). Laravel Rust is MIT licensed too.
