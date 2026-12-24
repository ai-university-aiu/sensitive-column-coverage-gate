<h1 align="center">Sensitive Column Coverage Gate</h1>

<p align="center">Founder: D. R. Dison (https://www.linkedin.com/in/d-r-dison)</p>

<p align="center">
  <img src="https://img.shields.io/badge/license-Apache--2.0-blue?style=for-the-badge" alt="license Apache--2.0">
  <img src="https://img.shields.io/badge/language-Rust-orange?style=for-the-badge" alt="language Rust">
  <img src="https://img.shields.io/badge/version-0.1.0-blue?style=for-the-badge" alt="version 0.1.0">
</p>

<p align="center"><strong>Fails a build when a schema column is unclassified, lacks an approved protection technique, or is reversible where it may not be.</strong></p>

---

## The problem

A table gains a `phone_number` column. Nobody classifies it. It flows into model training unreviewed. This gate turns the build red and names the column.

It checks what you **declare**. It does not detect personal data, apply masking, connect to a database, or check that a declared technique was really applied.

## Quick start

```
cargo build --release
B=target/release/sensitive_column_coverage_gate
$B check --schema conformance/inputs/users_new_column.sql --policy conformance/inputs/policy_map.json
```

```
finding unclassified_column: users.phone_number: the column has no declared class
columns: 5, findings: 1, warnings: 0, verdict: failed
```

(The two `sha256` lines printed first are left out here.)

## Commands

| Command | What it does |
|---|---|
| `check --schema S --policy P` | The gate. Exit 1 on any finding. |
| `table --schema S --policy P` | Prints every column with its class, technique, zone and status. Exit 0 even with findings. |
| `population --data D.csv --rules R.json` | Fails when a declared population group has too few rows or too small a share. |

Options: `--output-format text|json`, `--report LOCATION` (also writes the JSON report), `--schema-format json_schema|ddl|header_row|name_list`.

Exit codes: 0 success, 1 finding, 2 configuration or schema error, 3 unreadable input or location, 4 internal error.

## Inputs

* **Schema**: JSON Schema (`.json`), DDL text (`.sql`, `.ddl`), the header row of a file (`.csv`, `.tsv`), or one name per line (`.txt`, `.columns`). Nested fields are listed with full paths such as `address.city` or `visits[].day`.
* **Policy map** (JSON or YAML): techniques (each reversible or not), classes (sensitive, approved techniques, zones where reversal is allowed), an optional `default_zone`, and one declaration per column. See `conformance/inputs/policy_map.json` and `schemas/policy_map.schema.json`.
* **Population rules** (JSON or YAML): see `conformance/inputs/population_rules.json`. The report prints group names from the rules file and counts, never data values.

Findings: `unclassified_column`, `sensitive_column_without_technique`, `technique_not_approved`, `sensitive_class_has_no_approved_technique`, `reversal_not_allowed_in_zone`. A declaration naming no column is a warning.

## Fail closed, and its limits

The DDL reader is this project's own, small reader, not a full SQL parser. When it meets something that could hide a column, it stops with exit code 2 instead of guessing: `CREATE TABLE AS SELECT`, `LIKE`, `INHERITS`, snapshot and `REPLACE TABLE`, `SELECT INTO`, table statements not separated by semicolons, `DO` blocks and other dynamic SQL, unknown `ALTER TABLE` actions, and a `#` comment that does not start its line. Some valid scripts are therefore refused. A dialect form that was not thought of could still be read wrongly, so check the column list with `table` when you first adopt it.

Other limits:

* Views are not checked; each one found prints a warning.
* A JSON column (`JSONB` and the like) is one column.
* JSON Schema that leaves the set of fields open by default (no `additionalProperties: false`) is judged on the fields it lists.
* With a header row input, the tool cannot always tell a data row from a header. It refuses empty, numeric and `@` fields without printing them.
* Changes made outside the schema files you pass are not seen.
* Size limits: schema 16 MiB, policy and rules 4 MiB, data 256 MiB, 100,000 columns, 20,000 tables, 10,000 columns in a table.

## Cloud storage (optional, tested against emulators only)

The default build reads and writes local files only and has no network code. `cargo build --release --features cloud_storage` adds `gs://`, `s3://` and `abfss://` locations through the open source `object_store` crate, using each platform's standard credential variables.

| Platform | Tested against | Result | Real cloud |
|---|---|---|---|
| Open source, local files | this Linux machine | passed | not applicable |
| Amazon S3 | moto emulator | read and write passed | not tested |
| Azure Blob Storage | Azurite emulator | read and write passed | not tested |
| Google Cloud Storage | fake-gcs-server emulator | read passed; writes untested | not tested |

`STORAGE_EMULATOR_HOST` is accepted only for a loopback address, because it turns credentials off.

## Tests

`cargo test` runs 28 tests and `cargo test --all-features` runs 33, all passing. 3 of the 33 are emulator tests that only print a skip note unless `EMULATOR_TESTS=1` is set; with it set, all 33 passed with emulators on ports 5001, 4443 and 10000. Only Linux was tested.

## Documents

* `docs/` holds the seven design documents.
* `paper/` holds the paper.
* `CONSTITUTION.md` holds the rules of the tool family.

## License

Apache-2.0.
