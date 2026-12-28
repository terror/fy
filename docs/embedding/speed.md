# Speed

Turn on the `jit` feature and fy compiles busy functions to machine code while a script runs. Long loops and small functions called many times gain the most.

```console
cargo add fy --features jit
```

There's nothing else to do. A function starts out interpreted, and is compiled once it has been called, or has looped, about sixteen thousand times. Results and errors are the same either way.

## What it costs

The feature is off unless you ask for it, because it has a price:

- Your program takes longer to build and grows by a few megabytes.
- Compiling happens on the thread that runs the script. A small function takes about a millisecond at most, a long one up to about ten. Longer ones stay interpreted, so move a busy loop out of a very long function or script.
- A script that finishes in a millisecond or two gains nothing, and can be a few percent slower.
- The system has to allow a program to create machine code while it runs. Where it doesn't, scripts are interpreted as before.

It's built for 64-bit ARM and x86 processors.

## When it steps aside

A script is interpreted from start to finish while any of these is on:

- a [fuel limit](limits.md)
- a scope that another thread can interrupt
- [live repair](live.md)

A memory limit and [recording](recording.md) are fine.

The `fy` command has the feature on for ordinary runs. The REPL, `--record` and the playground on this website interpret everything.
