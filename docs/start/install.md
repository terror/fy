# Install

fy isn't on crates.io yet. Install the command from the repository. You need a recent stable Rust.

```sh
cargo install --git https://github.com/terror/fy fy
```

Put a program in a file and run it.

```sh
echo '(print "hello")' > hello.fy
fy hello.fy
```

Run `fy` on its own for a REPL. It waits for more input until your brackets are closed.

Don't want to install anything? The playground runs the same code in your browser.

To use fy from a Rust program, add the runtime.

```sh
cargo add --git https://github.com/terror/fy fy-runtime
```

Then read [Your first script](../embedding/first-script.md).
