# Limits

A script starts with no files, no network and no clock. It can compute, print, and use what you give it.

> fy hasn't had a security review. Limits keep honest scripts in line. Don't rely on them to contain hostile ones yet.

## Time

Fuel is spent on every call and every turn of a loop, and while sorting, comparing or printing large values. When it runs out the script stops, and it can't catch that error.

```rust
use fy::Vm;

let mut vm = Vm::new();

vm.fuel(Some(10_000));

let error = vm.scope(|scope| scope.run("loop", "(while true)").map(|_| ()));

assert_eq!(error.unwrap_err().to_string(), "out of fuel");
```

Fuel isn't refilled for you. Set it again before each run.

## Memory

`memory` sets how many bytes a script may hold on to. Past that it stops, and it can't catch that error either.

```rust
use fy::Vm;

let mut vm = Vm::new();

vm.memory(Some(1 << 20));

let source = "(define items []) (while true (set! items (cons 1 items)))";

let error = vm.scope(|scope| scope.run("hoard", source).map(|_| ()));

assert_eq!(error.unwrap_err().to_string(), "out of memory");
```

This counts what the script still uses, not the garbage it leaves behind. The collector needs room of its own, so plan for the process to use about three times the limit. What your own Rust functions allocate isn't counted.

## Output

`print` goes to standard output unless you send it somewhere else. Anything that implements `Write` works.

```rust
use fy::Vm;

let mut vm = Vm::new();

vm.output(std::io::sink());
```

## Input

`(read-line)` finds nothing until you give it something to read. Anything that implements `BufRead` works.

```rust
use fy::Vm;

# fn main() -> fy::Result {
let mut vm = Vm::new();

vm.input(std::io::Cursor::new("Ada"));

let name = vm.scope(|scope| {
  let value = scope.run("name", "(read-line)")?;

  scope.extract::<String>(value)
})?;

assert_eq!(name, "Ada");
# Ok(())
# }
```

## Modules

`import` fails until you say where modules come from.

```rust
use fy::{Error, Vm};

# fn main() -> fy::Result {
let mut vm = Vm::new();

vm.loader(|module| match module {
  "colors" => Ok(r#"(define red "f00") (export red)"#.into()),
  module => Err(Error::undefined_module(module)),
});

let red = vm.scope(|scope| {
  let value = scope.run("main", "(import colors) colors.red")?;

  scope.extract::<String>(value)
})?;

assert_eq!(red, "f00");
# Ok(())
# }
```

If your modules are files, people can add [packages](../language/packages.md) to them with `fy add`. For that, let the loader look for a missing `colors.fy` in the folder `.fy` next to it too.

A module can also bring Rust functions that only its own code can see. Put them in a `Package`:

```rust
use fy::{Package, Vm};

# fn main() -> fy::Result {
let mut vm = Vm::new();

let source = "(export area) (define (area side) (multiply side side))";

vm.package(
  Package::new("shapes", source)
    .function("multiply", |a: i64, b: i64| a * b),
);

let area = vm.scope(|scope| {
  let value = scope.run("main", "(import shapes) (shapes.area 3)")?;

  scope.extract::<i64>(value)
})?;

assert_eq!(area, 9);
# Ok(())
# }
```

## Library

The [library](../reference/library.md) is behind the `std` feature, and nothing in it is there until you add it. `contained` gives you every module that only computes. Those that reach outside are separate, so you decide on each one.

```rust
use fy::{Vm, library};

# fn main() -> fy::Result {
let mut vm = Vm::new();

for package in library::contained() {
  vm.package(package);
}

vm.package(library::time());

let text = vm.scope(|scope| {
  let value = scope.run("main", "(import fy/json) (json.write [1 nil])")?;

  scope.extract::<String>(value)
})?;

assert_eq!(text, "[1,null]");
# Ok(())
# }
```

`library::files()` lets a script read, change and remove any file your program can. `library::process(arguments)` lets it run any command.
