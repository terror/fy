# Embed fy in a Rust program

```sh
cargo add fy
```

| Feature | Adds |
| --- | --- |
| `std` | the library, one module at a time |
| `jit` | compiles busy functions to machine code; ignored while fuel is limited |
| `live` | attach to a running program, and record runs |

The Rust examples here are tested. Lines that start with `# ` are only there for
that: leave them out, or drop the `#`.

## Run a script and call into it

A `Vm` keeps definitions for as long as it lives. Values are handles that belong
to a scope, so turn them into Rust values with `extract` before the scope ends.

```rust
use fy::Vm;

# fn main() -> fy::Result {
let mut vm = Vm::new();

vm.function("shout", |text: String| text.to_uppercase())?;

vm.scope(|scope| {
  scope
    .run("greet.fy", r#"(define (greet name) (shout "hello, {name}"))"#)
    .map(|_| ())
})?;

let greeting = vm.scope(|scope| {
  let greet = scope.global("greet")?;

  let name = scope.value("Ada")?;

  let greeting = scope.call(greet, &[name])?;

  scope.extract::<String>(greeting)
})?;

assert_eq!(greeting, "HELLO, ADA");
# Ok(())
# }
```

- The first argument of `run` is the name that errors show.
- Arguments and results may be integers, `f64`, `bool`, `String`, `Vec<T>` and
  `Option<T>`, where `None` is `nil`. Results may also be `()` or `Result<T, E>`,
  where `Err` raises an error in the script.
- A closure passed to `scope` can't return a handle. End it with `.map(|_| ())`
  when you don't need the value.

## Build and read maps and lists

```rust
use fy::Vm;

# fn main() -> fy::Result {
let mut vm = Vm::new();

let ages = vm.scope(|scope| {
  let ages = scope.run("ages.fy", "{ada: 36 alan: 41}")?;

  scope
    .entries(ages)?
    .into_iter()
    .map(|(name, age)| {
      Ok((scope.extract::<String>(name)?, scope.extract::<i64>(age)?))
    })
    .collect::<fy::Result<Vec<(String, i64)>>>()
})?;

assert_eq!(ages, [("ada".into(), 36), ("alan".into(), 41)]);
# Ok(())
# }
```

`scope.items(list)` gives the handles in a list. `scope.list(&[...])`,
`scope.map(&[(key, value)])` and `scope.value(...)` go the other way.
`scope.get(object, "field")` only reads structs that you lent.

For a function that takes or gives such values, use
`vm.raw_function(name, |scope, arguments| ...)` and take the arguments apart with
`let [a, b] = fy::arguments(arguments)?;`.

## Lend your own structs

Don't clone data into the script. Describe the type once, then lend a value for
the length of a scope. Scripts read and change the struct itself.

```rust
use fy::{HostType, Vm};

struct Player {
  health: i64,
  name: String,
}

# fn main() -> fy::Result {
let mut vm = Vm::new();

vm.register(
  HostType::<Player>::new("Player")
    .field("health", |player| &mut player.health)
    .field("name", |player| &mut player.name)
    .method("heal", |player: &mut Player, amount: i64| {
      player.health += amount;
    }),
)?;

let mut player = Player {
  health: 10,
  name: "Ada".into(),
};

vm.scope(|scope| {
  scope.lend("player", &mut player)?;

  scope
    .run(
      "rest.fy",
      r#"
        (import host/player)

        (player.heal 5)
        (set! player.name "{player.name} the rested")
      "#,
    )
    .map(|_| ())
})?;

assert_eq!(player.health, 15);
assert_eq!(player.name, "Ada the rested");
# Ok(())
# }
```

- Lent values are the one thing where `(set! object.field value)` works.
- `.object("window", |app| &mut app.window)` is for a field that is itself a
  registered type.
- A script function may mention `player` and be called in a later scope, as long
  as something is lent under that name then.

## Allow only what is needed

A script starts with no files, network, clock, input or modules. Add what it
needs, one thing at a time.

```rust
use fy::Vm;

# fn main() -> fy::Result {
let mut vm = Vm::new();

vm.fuel(Some(1_000_000));
vm.memory(Some(16 << 20));
vm.output(std::io::sink());
vm.input(std::io::Cursor::new("some input"));

let error = vm
  .scope(|scope| scope.run("loop.fy", "(while true)").map(|_| ()))
  .unwrap_err();

assert_eq!(error.to_string(), "out of fuel");
# Ok(())
# }
```

- Fuel isn't refilled. Set it again before each run.
- fy hasn't had a security review. Limits keep honest scripts in line, so don't
  offer them as protection against hostile ones.

Modules come from a loader, or from a `Package` that also brings Rust functions
only it can see. With the `std` feature, `library::contained()` gives every module
that only computes. Allow `library::files()`, `library::process(arguments)` and
`library::time()` one by one, and only if the user wants scripts to have them.

```rust
use fy::{Error, Package, Vm};

# fn main() -> fy::Result {
let mut vm = Vm::new();

vm.loader(|module| match module {
  "colors" => Ok(r#"(export red) (define red "f00")"#.into()),
  module => Err(Error::undefined_module(module)),
});

vm.package(
  Package::new(
    "shapes",
    "(export area) (define (area side) (multiply side side))",
  )
  .function("multiply", |a: i64, b: i64| a * b),
);

let text = vm.scope(|scope| {
  let value = scope.run(
    "main.fy",
    r#"(import colors) (import shapes) "{colors.red} {(shapes.area 3)}""#,
  )?;

  scope.extract::<String>(value)
})?;

assert_eq!(text, "f00 9");
# Ok(())
# }
```

## Errors

`error.to_string()` gives `file:line:column: message`, and
`error.diagnostics()` has the span and source to draw your own. A failed script
leaves the `Vm` working, so show the error and go on.

`fy check` doesn't know the functions your program adds and reports them as not
defined. Versions after 0.4.0 take their names, as in
`fy check --define shout,spawn scripts`. Until then, run such scripts in a test of
the Rust program.

## Read more

- [Lending](https://raw.githubusercontent.com/terror/fy/master/docs/embedding/lending.md)
- [Limits](https://raw.githubusercontent.com/terror/fy/master/docs/embedding/limits.md)
- [Live repair](https://raw.githubusercontent.com/terror/fy/master/docs/embedding/live.md)
- [Recording](https://raw.githubusercontent.com/terror/fy/master/docs/embedding/recording.md)
- [Speed](https://raw.githubusercontent.com/terror/fy/master/docs/embedding/speed.md)
- [The crate](https://docs.rs/fy)
