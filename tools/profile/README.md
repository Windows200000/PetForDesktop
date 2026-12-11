# Profiling (external only, no code in the app)

On the desktop PC (samply + Windows Performance Toolkit installed):

1. Build with symbols, without changing Cargo.toml:
   `$env:CARGO_PROFILE_RELEASE_DEBUG='line-tables-only'; $env:CARGO_PROFILE_RELEASE_STRIP='none'; $env:CARGO_TARGET_DIR='target-prof'`
   then `cargo test --release --no-run` (prints the test exe) or `cargo build --release`.
2. Record: `samply record -s -o run.json.gz -- <exe> [test names]`
   (leave out --unstable-presymbolicate: its sidecar has no names and hides the PDB).
3. Table: `proftable.ps1 -Profile run.json.gz -SymDir <folder with the .pdb>`
   Self = time in the function itself, total = it plus what it calls. CPU time, so waiting costs nothing.
