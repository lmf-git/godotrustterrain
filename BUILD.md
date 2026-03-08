# Build

## Requirements
- Rust (stable) — https://rustup.rs
- Godot 4.6

## Build & run

```sh
# Build debug (fast compile, slower terrain gen)
make

# Build release (slow compile, full performance)
make release

# Then open godot/ in Godot 4.6 and press Play.
```

`make` compiles the Rust library, copies it to `godot/bin/`, and ad-hoc signs it
(required on macOS 15+). Run `make` again after any Rust code change.

## Clean

```sh
make clean
```
