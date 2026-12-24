# Lending

Most scripting languages want to own the data they work on, so you end up cloning it or wrapping it. fy borrows it.

Describe your type once, then lend a value for the length of a scope.

```rust
use fy_runtime::{HostType, Vm};

struct Player {
  health: i64,
  name: String,
}

# fn main() -> fy_runtime::Result {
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
      "rest",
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

- **`(import host/player)`** names a slot. Whatever you lend as `player` fills it.
- **Reads and writes are live.** `(set! player.name ...)` changes your struct, there and then.
- **Each borrow lasts one step.** Rust's rules still hold, and a clash is an error in the script, not a crash.

## After the loan

A script may keep a function that mentions `player`. If it runs while nothing is lent, it gets an error. Lend another player and the same function works on that one.

```rust
use fy_runtime::{HostType, Vm};

struct Player {
  health: i64,
}

# fn main() -> fy_runtime::Result {
let mut vm = Vm::new();

vm.register(
  HostType::<Player>::new("Player")
    .field("health", |player| &mut player.health),
)?;

vm.scope(|scope| {
  scope
    .run(
      "health",
      "(import host/player) (define (health) player.health)",
    )
    .map(|_| ())
})?;

let error = vm.scope(|scope| {
  let health = scope.global("health")?;

  scope.call(health, &[]).map(|_| ())
});

assert_eq!(
  error.unwrap_err().to_string(),
  "health:1:39: `player` is not lent",
);
# Ok(())
# }
```

## Structs inside structs

Use `object` for a field that is itself a registered type. The script reaches through it, as in `app.window.title`, and nothing is copied on the way.
