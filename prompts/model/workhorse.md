Keep the Cargo workspace at `/work`. The factory builds and checks `/work/Cargo.toml`, so never put the crate in a directory of its own such as `/work/day5`. Before you finish, run `cd /work && cargo build --release && cargo test` and fix anything that fails.

For a change to an existing file, use the edit tool on the lines that change; rewrite a whole file only when most of it changes.
