# Benchmarks

The same small programs, written for four languages you can put inside a Rust program. Each number is the best time over at least half a second of runs, so lower is better.

| | fy with `jit` | Steel | Rhai | Lua 5.4 |
| --- | ---: | ---: | ---: | ---: |
| `fib`: function calls | 5.27 ms | 35.76 ms | 183.64 ms | 6.58 ms |
| `loop`: whole numbers | 3.67 ms | 97.02 ms | 145.51 ms | 6.08 ms |
| `mandelbrot`: decimals | 5.50 ms | 62.65 ms | 115.66 ms | 3.86 ms |
| `closures` | 5.35 ms | 42.18 ms | 103.63 ms | 4.17 ms |
| `queens`: search | 1.02 ms | 2.47 ms | 4.87 ms | 0.32 ms |
| `lists`: map, filter, fold | 5.75 ms | 20.54 ms | 76.38 ms | 2.27 ms |
| `sort`: 10,000 numbers | 2.19 ms | 3.71 ms | 2.80 ms | 2.05 ms |
| `maps`: 2,000 string keys | 0.88 ms | 1.47 ms | 2.06 ms | 0.44 ms |
| `words`: splitting and counting text | 2.54 ms | 3.32 ms | 4.17 ms | 0.80 ms |
| `trees`: many short-lived lists | 5.01 ms | 25.89 ms | 155.73 ms | 11.41 ms |
| start, then run `1` | 0.20 ms | 69.30 ms | 0.07 ms | 0.02 ms |

These are with the [`jit` feature](../embedding/speed.md), which the `fy` command has on. Without it, `fib` takes 25 ms, `loop` 22 ms, `mandelbrot` 14 ms, `closures` 19 ms, `lists` 15 ms and `trees` 16 ms. The others stay about the same.

fy is ahead of Steel on all of these. Next to Lua it's faster at `fib`, `loop` and `trees`, about level on `sort`, and slower at the rest: a little on `closures`, and about three times on `queens` and `words`.

Measured on an Apple M2 Pro with Rust 1.101.0, Steel 0.8.3 without its optional JIT, Rhai 1.27.0 and Lua 5.4 through mlua 0.12.3. Small programs like these say little about yours, so measure your own.

The programs are in `bench/programs`. To run them:

```console
cd bench
cargo run --release
```
