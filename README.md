# Umodo-Training

**Training**, a main app of [Umodo](https://github.com/BigHead-Himself/Umodo-Core): first-party, its own process.
Exercise planning and logging.

| File | What |
|---|---|
| `src/model.rs` | Exercises, routines, regimes; sets, sessions and batteries. |
| `src/schedule.rs` | The regime day by day, and which muscles had how much. |
| `src/train.rs` | The clock with its two buttons, guesses for forgotten ones, pauses. |
| `src/editor.rs` | What is selected: exercise, routine, regime, session, battery. |
| `tests/` | Goes through the app as somebody does who uses it, on a made-up home. |
| `examples/look.rs` | Pictures of it, for looking at changes. |

Exercises, routines and regimes are items of Umodex. Every set is a record of the kind `training.set`, to the millisecond; a whole training is one of the kind `training.battery`.

The app talks to the core through `umodo-sdk` and draws with `metalcore`; what the main apps share is `umodo-kit`. All of
them are crates of Umodo-Core, pinned to one commit in `Cargo.toml` (`rev`) and fetched with git itself
(`.cargo/config.toml`), so with your GitHub login.

```
cargo test
cargo build --release
```

Umodo starts the app from its package. `umodo-pack` in Umodo-Core asks the program what it is (`--manifest`), makes the
package and puts it into a main folder, at `packages/apps/main/training/<version>`:

```
umodo-pack target/release/training.exe --to <main folder>
```
