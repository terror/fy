# Macros

A function gets values. A macro gets code, and answers with the code to run in its place. Use one when a function can't do the job, such as when an argument should run twice, or not at all.

```fy
(macro (repeat count body ...)
  (for (_ (range 0 count))
    body ...))

(repeat 2
  (print "hello"))
```

```output
hello
hello
```

After `macro` comes the shape of the call, then what it turns into. A name in the shape stands for whatever code was written there.

## Any number of things

`...` after a name matches any number of things. Put `...` after it again to write them all out. It works on a whole shape too.

```fy
(macro (table (name value) ...)
  {(: name value) ...})

(print (table (width 3) (height 4)))
```

```output
{width: 3 height: 4}
```

`(: name value)` is the long way to write `name: value`, for when the label comes from the macro. `(. object field)` does the same for `object.field`.

## Several shapes

Give the name on its own, then one arm for each shape. The first that fits is used. A macro may use itself.

```fy
(macro any
  (any) => false
  (any value) => value
  (any first rest ...) =>
    (let (value first)
      (if value value (any rest ...))))

(print (any false nil 3))
```

```output
3
```

A call that fits none of them is an error.

```fy
(macro (swap a b)
  (let (old a)
    (set! a b)
    (set! b old)))

(swap 1)
```

```output
error: expected `(swap a b)`
```

## Names don't clash

Names a macro makes up are its own. `swap` uses `old`, and still works on a variable of yours called `old`.

```fy
(macro (swap a b)
  (let (old a)
    (set! a b)
    (set! b old)))

(define old 1)
(define new 2)

(swap old new)

(print old new)
```

```output
2 1
```

It goes the other way too. The names a macro uses mean what they meant where it was written, whatever they are called where it is used.

To define something the caller can use, take its name as an argument.

```fy
(macro (define-pair first second value)
  (define first value)
  (define second value))

(define-pair a b 5)

(print a b)
```

```output
5 5
```

## Where they go

Macros are defined at the top of a file, and can be used anywhere in it. `export` and `import` work on them like on anything else, and an exported macro may use and change names its file keeps private.

A macro isn't a value, so it can't be passed to a function.

## Changing one

In the REPL, or [while your program runs](../embedding/live.md), define a macro again and every function that uses it changes too. If one of them no longer fits, you see which, and nothing changes. Define both together then.

A value the old macro worked out stays as it was, and so does a function that a macro defined for you.
