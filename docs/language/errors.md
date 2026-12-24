# Errors

`error` stops with a message. `raise` stops with any value you like, usually a struct. An error nobody catches ends the program and points at the line.

```fy
(define (withdraw balance amount)
  (when (> amount balance)
    (error "not enough money"))
  (- balance amount))

(print (withdraw 10 4))
(withdraw 10 40)
```

```output
6
error: not enough money
```

## Catching

`catch` takes patterns, just like `match`. An error that fits none of them keeps going. The built-in errors are an `Error` struct with a message.

```fy
(struct NotFound name)

(define (find-user name)
  (if (= name "Ada")
    {name: age: 36}
    (raise (NotFound name))))

(define (age-of name)
  (try (get (find-user name) "age")
    (catch
      (NotFound name) => "no {name} here"
      (Error message) => "broken: {message}")))

(print (age-of "Ada"))
(print (age-of "Bob"))
```

```output
36
no Bob here
```

## Cleaning up

`finally` runs whether or not something went wrong.

```fy
(try
  (print "working")
  (finally
    (print "tidying up")))
```

```output
working
tidying up
```

Running out of [fuel or memory](../embedding/limits.md) can't be caught, so a script can't use `try` to outlive its limits.
