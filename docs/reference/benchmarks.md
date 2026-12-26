# Benchmarks

The same small programs, written for four languages you can put inside a Rust program. Each number is the best time over at least half a second of runs, so lower is better.

| | fy with `jit` | Steel | Rhai | Lua 5.4 |
| --- | ---: | ---: | ---: | ---: |
| `fib`: function calls | 5.26 ms | 35.80 ms | 183.49 ms | 6.57 ms |
| `loop`: whole numbers | 3.61 ms | 95.34 ms | 144.31 ms | 6.06 ms |
| `mandelbrot`: decimals | 5.48 ms | 63.06 ms | 114.09 ms | 3.84 ms |
| `closures` | 5.38 ms | 41.90 ms | 102.19 ms | 4.19 ms |
| `queens`: search | 1.02 ms | 2.46 ms | 4.83 ms | 0.32 ms |
| `lists`: map, filter, fold | 5.65 ms | 20.30 ms | 75.05 ms | 2.29 ms |
| `sort`: 10,000 numbers | 2.06 ms | 3.75 ms | 2.79 ms | 2.05 ms |
| `maps`: 2,000 string keys | 1.02 ms | 1.48 ms | 2.05 ms | 0.44 ms |
| `trees`: many short-lived lists | 4.97 ms | 25.66 ms | 153.93 ms | 11.49 ms |
| start, then run `1` | 0.20 ms | 68.45 ms | 0.07 ms | 0.02 ms |

These are with the [`jit` feature](../embedding/speed.md), which the `fy` command has on. Without it, `fib` takes 25 ms, `loop` 22 ms, `mandelbrot` 14 ms, `closures` 19 ms, `lists` 15 ms and `trees` 16 ms. The others stay about the same.

fy is ahead of Steel on all of these. Next to Lua it's faster at `fib`, `loop` and `trees`, about level on `sort`, and slower at the rest: a little on `closures`, and about three times on `queens`.

Measured on an Apple M2 Pro with Rust 1.101.0, Steel 0.8.3 without its optional JIT, Rhai 1.27.0 and Lua 5.4 through mlua 0.12.3. Small programs like these say little about yours, so measure your own.

The programs are in `bench/programs`. To run them:

```console
cd bench
cargo run --release
```
