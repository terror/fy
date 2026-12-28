# Benchmarks

The same small programs, written for four languages you can put inside a Rust program. Each number is the best time over at least half a second of runs, so lower is better.

| | fy with `jit` | Steel | Rhai | Lua 5.4 |
| --- | ---: | ---: | ---: | ---: |
| `fib`: function calls | 5.26 ms | 35.98 ms | 181.00 ms | 6.60 ms |
| `loop`: whole numbers | 3.57 ms | 94.80 ms | 144.91 ms | 6.06 ms |
| `mandelbrot`: decimals | 5.55 ms | 63.25 ms | 115.88 ms | 3.83 ms |
| `closures` | 3.76 ms | 42.61 ms | 101.85 ms | 4.17 ms |
| `queens`: search | 0.81 ms | 2.48 ms | 4.81 ms | 0.32 ms |
| `lists`: map, filter, fold | 4.02 ms | 20.65 ms | 75.30 ms | 2.26 ms |
| `sort`: 10,000 numbers | 2.12 ms | 3.71 ms | 2.79 ms | 1.97 ms |
| `maps`: 2,000 string keys | 0.65 ms | 1.48 ms | 2.02 ms | 0.41 ms |
| `words`: splitting and counting text | 1.73 ms | 3.32 ms | 4.14 ms | 0.77 ms |
| `trees`: many short-lived lists | 4.22 ms | 25.54 ms | 154.98 ms | 11.43 ms |
| start, then run `1` | 0.10 ms | 70.73 ms | 0.07 ms | 0.02 ms |

These are with the [`jit` feature](../embedding/speed.md), which the `fy` command has on. Without it, `fib` takes 26 ms, `loop` 22 ms, `mandelbrot` 15 ms, `closures` 19 ms, `lists` 14 ms, `words` 2.2 ms and `trees` 16 ms. The others stay about the same.

The first `Vm` in a process takes longer to start than the table says, because the later ones share some of its work.

fy is ahead of Steel on all of these. Next to Lua it's faster at `fib`, `loop`, `closures` and `trees`, about level on `sort`, and slower at the rest: about one and a half times on `mandelbrot` and `maps`, twice on `lists` and `words`, and two and a half times on `queens`.

Measured on an Apple M2 Pro with Rust 1.101.0, Steel 0.8.3 without its optional JIT, Rhai 1.27.0 and Lua 5.4 through mlua 0.12.3. Small programs like these say little about yours, so measure your own.

The programs are in `bench/programs`. To run them:

```console
cd bench
cargo run --release
```
