# Design notes

Each section gives a decision, the reason for it, and what it costs.

## Why Laravel Rust, and why pinned

The framework supplies routing, validation, models, migrations, a queue and test tools, so the code here is mostly about
CSV files. It is a separate framework for Rust, built on Axum and Tokio, not an extension for PHP. It is in beta, so the
version is pinned exactly (`=0.7.0`) and `Cargo.lock` is committed: a build next month uses the same code as today.

The official crate is `laravel-rust`. The crate called `laravel` on crates.io is an unrelated package.

## Why a queue

Importing a large file takes longer than a web request should. The upload only stores the file and creates an import with
its job, then answers. Both are in one database transaction, and the framework pushes the job after the commit, so a
worker never sees a job whose import does not exist yet. The queue lives in PostgreSQL, which avoids running Redis.

## Reading the file: one line at a time

The reader holds one line, and at most 64 KB of it, so memory doesn't depend on the file's size. `csv-core` splits a line
into cells.

A normal CSV parser lets a quoted cell contain line breaks. Then a single missing quote swallows the rest of the file into
one enormous cell. Treating each line as a complete record means a missing quote costs one row, and line numbers in the
report are exact. The cost is that a legitimate line break inside a cell is rejected.

## Async database, blocking file

Reading and checking rows is ordinary blocking work, so it runs on a blocking thread (`task::spawn_blocking`). Saving is
async. A channel that holds two batches connects them:

- If the database is slow, the channel fills and the reader waits. That is backpressure, and it bounds memory.
- If the job fails or times out, the receiving end is dropped, the reader's next send fails, and the thread stops.
  Blocking threads can't be cancelled from outside, so this matters.

## Money

Prices never become floating-point numbers. The text is normalised to digits and a point, parsed into an exact `Decimal`,
and stored as `NUMERIC(14,4)`.

When a price has both a comma and a point, the last one marks the decimals. When it has only one of them followed by
exactly three digits (`1.234`), there is no way to know which is meant. The importer refuses the row, because a wrong
guess changes the price a thousandfold.

## Running twice gives the same result

A job can run more than once: the user uploads the same file again, an attempt fails, or a worker is killed and another
picks the job up. So:

- Products have a unique key on supplier and SKU, and each batch is an upsert.
- A retry starts again from the first line. Resuming from a saved position would be faster but needs more state to get
  wrong.
- Each batch and the import's counts are saved in one transaction, so they always agree.
- Each attempt writes its own report file, and only the attempt that finishes publishes one.
- PostgreSQL won't upsert the same key twice in one statement, so a batch keeps only the last line for each SKU.

One case remains: an older file is retried after a newer one was imported, which would put old prices back. A job first
checks whether a later import for the same supplier has started, and fails if so.

## Which failures are retried

A database error may pass, so the job gets three attempts. A file without the right header will never work, so it fails at
once with a message for the user. Other errors show a general message on the page, and the detail goes to the log and the
`failed_jobs` table.

## Security

- The upload is limited by size (100 MB) and by its `.csv` extension. A CSV has no signature, so the real type check is
  whether the header can be read.
- The file is stored under a random name. The user's file name is only displayed, and the templates escape it.
- Spreadsheets run a cell that starts with `=`, `+`, `-` or `@` as a formula. The report puts a quote mark in front of
  such cells.
- Web forms have CSRF protection from the framework. The API has no session, so it does not need it.

## What the beta framework needed

No core feature was missing or broken in 0.7.0, so there are no workarounds. Three behaviours are worth knowing:

- **A route is identified by its handler.** If two routes share a handler, a page that links to it fails when it renders,
  not when it compiles. The web and API reports therefore have separate handlers.
- **The API is open to every website by default.** `src/config/cors.rs` turns that off, because this app has no login.
- **Template mistakes only show at run time.** Column names and queries are checked by the compiler, but route names in a
  template are not, so the tests render every page.
