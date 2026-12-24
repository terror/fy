# Benchmarks

The same small programs, written for four languages you can put inside a Rust program. Each number is the best time over at least half a second of runs, so lower is better.

| | fy | Steel | Rhai | Lua 5.4 |
| --- | ---: | ---: | ---: | ---: |
| `fib`: function calls | 23.98 ms | 36.35 ms | 180.35 ms | 6.71 ms |
| `loop`: whole numbers | 23.53 ms | 96.23 ms | 152.10 ms | 6.10 ms |
| `mandelbrot`: decimals | 20.75 ms | 61.72 ms | 120.79 ms | 3.87 ms |
| `closures` | 20.13 ms | 41.82 ms | 105.77 ms | 4.16 ms |
| `queens`: search | 1.19 ms | 2.49 ms | 4.87 ms | 0.32 ms |
| `lists`: map, filter, fold | 18.53 ms | 20.92 ms | 76.06 ms | 2.27 ms |
| `sort`: 10,000 numbers | 2.05 ms | 3.73 ms | 2.87 ms | 2.05 ms |
| `maps`: 2,000 string keys | 1.83 ms | 1.48 ms | 2.09 ms | 0.42 ms |
| start, then run `1` | 0.14 ms | 70.95 ms | 0.07 ms | 0.02 ms |

fy is ahead of Steel everywhere but `maps`. Lua is a C program with decades of tuning, and is still three to eight times faster at most of these.

Measured on an Apple M2 Pro with Rust 1.100.1, Steel 0.8.3 without its optional JIT, Rhai 1.27.0 and Lua 5.4 through mlua 0.12.3. Small programs like these say little about yours, so measure your own.

The programs are in `bench/programs`. To run them:

```console
cd bench
cargo run --release
```
