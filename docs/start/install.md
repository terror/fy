# Install

Install the `fy` command with [cargo](https://doc.rust-lang.org/cargo/index.html). You need a recent stable Rust.

```sh
cargo install fy-cli
```

Or install it with [Homebrew](https://brew.sh).

```sh
brew install terror/tap/fy
```

The [releases page](https://github.com/terror/fy/releases) has binaries for Linux, macOS and Windows.

Put a program in a file and run it.

```sh
echo '(print "hello")' > hello.fy
fy hello.fy
```

Run `fy` on its own for a REPL. It waits for more input until your brackets are closed.

Don't want to install anything? The playground runs the same code in your browser.

To use fy from a Rust program, add the library.

```sh
cargo add fy
```

Then read [Your first script](../embedding/first-script.md).
