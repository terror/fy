# Functions

`(define (name ...) ...)` names one, and `fn` makes one without a name. A body can hold several expressions, and the last is the result.

```fy
(define (square x) (* x x))

(print (map [1 2 3] square))
(print (map [1 2 3] (fn (x) (* x 10))))
```

```output
[1 4 9]
[10 20 30]
```

## Labels

A label with a value after it has a default. A label with nothing after it must be given. Labels come last, and callers may give them in any order.

```fy
(define (connect host port: retries: 3)
  "{host}:{port}, {retries} tries")

(print (connect "example.com" port: 80))
```

```output
example.com:80, 3 tries
```

## The rest

`&` collects the arguments that are left. In a call it does the reverse and spreads a list out. Spreading a map passes its entries as labels.

```fy
(define (log level & parts)
  (print "[{level}]" (join parts " ")))

(log "info" "ready" "to" "go")
(log & ["warning" "low" "battery"])
```

```output
[info] ready to go
[warning] low battery
```

## Loops

`for` walks a list. A named `let` is a loop you call to go round again. That call is a jump, not a deeper call, so a loop can run forever without using more memory.

```fy
(for (name ["Ada" "Alan"])
  (print "hello {name}"))

(define (factorial n)
  (let loop (n n total 1)
    (if (= n 0)
      total
      (loop (- n 1) (* total n)))))

(print (factorial 20))
```

```output
hello Ada
hello Alan
2432902008176640000
```

## Remembering

Functions keep the variables around them. `set!` gives a variable a new value.

```fy
(define (counter)
  (define count 0)
  (fn ()
    (set! count (+ count 1))
    count))

(define next (counter))

(next)
(next)
(print (next))
```

```output
3
```
