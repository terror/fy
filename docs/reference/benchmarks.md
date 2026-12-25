# Benchmarks

The same small programs, written for four languages you can put inside a Rust program. Each number is the best time over at least half a second of runs, so lower is better.

| | fy | Steel | Rhai | Lua 5.4 |
| --- | ---: | ---: | ---: | ---: |
| `fib`: function calls | 25.89 ms | 35.66 ms | 184.25 ms | 6.57 ms |
| `loop`: whole numbers | 21.47 ms | 95.78 ms | 145.83 ms | 6.06 ms |
| `mandelbrot`: decimals | 13.69 ms | 62.08 ms | 116.84 ms | 3.92 ms |
| `closures` | 17.77 ms | 42.23 ms | 103.09 ms | 4.19 ms |
| `queens`: search | 1.25 ms | 2.51 ms | 4.89 ms | 0.32 ms |
| `lists`: map, filter, fold | 19.14 ms | 20.66 ms | 77.29 ms | 2.29 ms |
| `sort`: 10,000 numbers | 1.97 ms | 3.74 ms | 2.83 ms | 2.05 ms |
| `maps`: 2,000 string keys | 1.41 ms | 1.48 ms | 2.03 ms | 0.43 ms |
| `trees`: many short-lived lists | 17.47 ms | 25.80 ms | 154.76 ms | 11.45 ms |
| start, then run `1` | 0.17 ms | 70.61 ms | 0.07 ms | 0.02 ms |

fy is ahead of Steel on all of these, but only just on `maps` and `lists`. Lua is a C program with decades of tuning, and is still three to eight times faster at most of these.

Measured on an Apple M2 Pro with Rust 1.101.0, Steel 0.8.3 without its optional JIT, Rhai 1.27.0 and Lua 5.4 through mlua 0.12.3. Small programs like these say little about yours, so measure your own.

The programs are in `bench/programs`. To run them:

```console
cd bench
cargo run --release
```
