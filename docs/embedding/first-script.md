# Your first script

A `Vm` holds everything a script needs. You work with it inside a **scope**, and values stay valid until the scope ends.

```rust
use fy_runtime::Vm;

# fn main() -> fy_runtime::Result {
let mut vm = Vm::new();

let total = vm.scope(|scope| {
  let value = scope.run("sum", "(fold [1 2 3] 0 +)")?;

  scope.extract::<i64>(value)
})?;

assert_eq!(total, 6);
# Ok(())
# }
```

The first argument to `run` is a name to show in errors. `extract` turns the result into a Rust value, or gives an error if it is the wrong kind.

## Call a script's function

Definitions stay in the `Vm`, so you can load a script once and call into it for as long as you like.

```rust
use fy_runtime::Vm;

# fn main() -> fy_runtime::Result {
let mut vm = Vm::new();

vm.scope(|scope| {
  scope
    .run("greet", r#"(define (greet name) "hello, {name}")"#)
    .map(|_| ())
})?;

let greeting = vm.scope(|scope| {
  let greet = scope.global("greet")?;

  let name = scope.value("Ada")?;

  let greeting = scope.call(greet, &[name])?;

  scope.extract::<String>(greeting)
})?;

assert_eq!(greeting, "hello, Ada");
# Ok(())
# }
```

## Give scripts your own functions

Any Rust function whose arguments and result convert to fy values will do.

```rust
use fy_runtime::Vm;

# fn main() -> fy_runtime::Result {
let mut vm = Vm::new();

vm.function("shout", |text: String| text.to_uppercase())?;

let text = vm.scope(|scope| {
  let value = scope.run("shout", r#"(shout "hello")"#)?;

  scope.extract::<String>(value)
})?;

assert_eq!(text, "HELLO");
# Ok(())
# }
```

A function that returns an `Err` raises an error in the script, and `None` becomes `nil`.
