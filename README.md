# logpulse

A lightweight CLI tool that scans a `.log` file and reports the count of `INFO`, `WARN`, and `ERROR` lines along with the top 3 most frequent error messages. Zero external dependencies.

## Build

```bash
cargo build --release
```

Binary: `target/release/logpulse`

## Run

```bash
./target/release/logpulse app.log
./target/release/logpulse app.log --json
```

Or directly via cargo:

```bash
cargo run --release -- app.log --json
```

## Test

```bash
cargo test
```

## Output

Text:

```
INFO : 120
WARN : 14
ERROR: 7

Top errors:
  1. [3x] Database timeout
  2. [2x] Disk full
  3. [1x] Auth failed
```

JSON (`--json`):

```json
{"info":120,"warn":14,"error":7,"top_errors":[{"message":"Database timeout","count":3}]}
```

## Supported line formats

The log level must appear within the first 6 tokens of a line and must be **UPPERCASE**:

- `2024-05-01 12:00:00 ERROR Database timeout`
- `[WARN] disk almost full`
- `INFO: server started`

`WARNING` is counted as `WARN`. Lines without a recognized level are ignored.