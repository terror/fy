# Live repair

Attach to your program while it runs, look around, and change it. When a script fails, it stops where it is, so you can fix the function and carry on from the same spot.

Turn on the `live` feature.

```sh
cargo add fy --features live
```

Then pick a file. Your program writes down there how to reach it.

```rust,no_run
use fy::Vm;

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut vm = Vm::new();

fy::live::attach(&mut vm, "game.live")?;

vm.scope(|scope| scope.run("game", "(while true)").map(|_| ()))?;
# Ok(())
# }
```

Attach from another terminal.

```sh
fy attach game.live
```

What you type runs inside your program, between two steps of the script. Define a function again and the next call uses the new one.

## Fix an error

Say a script calls `(area nil)`, and `area` multiplies.

```text
error: expected number, found nil
   ╭─[ game:2:3 ]
   │
 2 │   (* side side))
   │   ──────┬──────
   │         ╰──────── expected number, found nil
   │
   │ note: in `area`, reached from game:4:1
───╯
paused in `area` at game:2:3, try `:help`
paused> side
nil
paused> (define (area side) (if (nil? side) 0 (* side side)))
paused> :retry
```

The script carries on as if the first call had worked. While it is paused, you can use the variables of the call that failed, and change them with `set!`. A retry still starts from the arguments the call was given.

| | |
| --- | --- |
| `:abort` | lets the error go |
| `:frame 1` | looks inside another call |
| `:load shapes.fy` | runs a file of definitions, to pick up what you changed in your editor |
| `:retry` | makes the call again, with the arguments it had |
| `:retry 1` | goes back further, to the call that made this one |
| `:return 0` | skips the call and uses this value |
| `:stack` | shows the calls and their variables |

A retry starts the call from its beginning. Anything it already printed or changed happens twice.

## When it stops

A script only pauses while someone is attached. Otherwise errors reach your program as they always do. An error that the script catches itself never pauses it.

The thread that runs the script waits while it is paused. It goes on when you answer or when you leave, and leaving lets the error go.

## When nothing is running

You're answered while a script runs. If your program spends time elsewhere, call `poll` now and then, for example once per frame.

```rust
use fy::Vm;

let mut vm = Vm::new();

vm.poll();
```

A Rust function that takes long can do the same with `scope.poll()?`.

## Who can attach

Only programs on the same machine can reach yours, and only those that can read the file. It holds a new secret each time, and on Unix nobody but you can open it. Whoever attaches can do anything a script can, so leave this out of what you ship, unless you want it there.
