# Benchmarks

The same small programs, written for four languages you can put inside a Rust program. Each number is the best time over at least half a second of runs, so lower is better.

| | fy with `jit` | Steel | Rhai | Lua 5.4 |
| --- | ---: | ---: | ---: | ---: |
| `fib`: function calls | 5.14 ms | 35.05 ms | 178.13 ms | 6.38 ms |
| `loop`: whole numbers | 3.53 ms | 94.11 ms | 140.62 ms | 5.91 ms |
| `mandelbrot`: decimals | 5.43 ms | 61.48 ms | 112.77 ms | 3.75 ms |
| `closures` | 5.13 ms | 41.10 ms | 100.45 ms | 4.06 ms |
| `queens`: search | 1.25 ms | 2.41 ms | 4.73 ms | 0.32 ms |
| `lists`: map, filter, fold | 5.54 ms | 20.10 ms | 72.64 ms | 2.22 ms |
| `sort`: 10,000 numbers | 1.94 ms | 3.63 ms | 2.72 ms | 2.01 ms |
| `maps`: 2,000 string keys | 1.39 ms | 1.45 ms | 2.01 ms | 0.44 ms |
| `trees`: many short-lived lists | 4.94 ms | 24.82 ms | 152.36 ms | 10.99 ms |
| start, then run `1` | 0.17 ms | 67.43 ms | 0.07 ms | 0.02 ms |

These are with the [`jit` feature](../embedding/speed.md), which the `fy` command has on. Without it, `fib` takes 23 ms, `loop` 20 ms, `mandelbrot` 13 ms, `closures` 18 ms, `lists` 17 ms and `trees` 16 ms. The others stay about the same.

fy is ahead of Steel on all of these, but only just on `maps`. Next to Lua it's faster at `fib`, `loop` and `trees`, about level on `sort`, and slower at the rest: a little on `closures`, and up to four times on `queens`.

Measured on an Apple M2 Pro with Rust 1.101.0, Steel 0.8.3 without its optional JIT, Rhai 1.27.0 and Lua 5.4 through mlua 0.12.3. Small programs like these say little about yours, so measure your own.

The programs are in `bench/programs`. To run them:

```console
cd bench
cargo run --release
```
