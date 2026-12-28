# Recording

When a script goes wrong in a game or a server, the hard part is getting it to happen again. Record the run, and you can go back through it on your own machine, without your program.

Turn on the `live` feature, then say where the recording goes.

```rust,no_run
use fy::{HostType, Vm};

struct Player {
  health: i64,
}

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut vm = Vm::new();

vm.register(
  HostType::<Player>::new("Player")
    .field("health", |player| &mut player.health),
)?;

fy::live::record(&mut vm, "game.run")?;

vm.scope(|scope| {
  scope
    .run(
      "game",
      "(import host/player)
       (define (update damage)
         (set! player.health (- player.health damage)))",
    )
    .map(|_| ())
})?;

let mut player = Player { health: 10 };

for damage in [1, 2, 3] {
  vm.scope(|scope| {
    scope.lend("player", &mut player)?;

    let update = scope.global("update")?;

    let damage = scope.value(damage)?;

    scope.call(update, &[damage]).map(|_| ())
  })?;
}
# Ok(())
# }
```

Then step through it. [Tools](../reference/tools.md) shows the commands.

```sh
fy replay game.run
```

## What it holds

- the code you ran, and the modules it imported
- every call you made into the script, with its arguments
- what your functions and methods returned, and every field the script read
- the input it read, and the limits you set
- where the script was when you interrupted it

Your structs aren't in there, only what the script saw of them. So in a replay you can look at every variable of the script, but not at a field it never read.

## What it can't hold

Recording stops the script with an error when it meets one of these:

- a function of yours that returns or raises a script function or a struct made by a script
- a function of yours that calls back into the script
- a call to a script function that has no name
- a value nested more than 32 deep, or with more than a million parts

Each entry is written as it happens, so the file is complete up to a crash. It grows with every value that crosses from Rust, so don't leave it on for a server that runs for weeks.
