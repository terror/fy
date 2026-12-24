(macro (repeat count body ...)
  (let loop (remaining count)
    (when (> remaining 0)
      body ...
      (loop (- remaining 1)))))

(macro any
  (any) => false
  (any value) => value
  (any first rest ...) =>
    (let (value first)
      (if value value (any rest ...))))

(macro (match-or-nil value pattern => result ...)
  (match value
    pattern => result ...
    _ => nil))

(macro (define-logger name level)
  (define (name & parts)
    (print level (join parts " "))))

(define-logger warn "warning:")

(define value 5)

(repeat 2
  (warn "low" "disk"))

(print (any false nil value))

(print
  (match-or-nil value
    1 => "one"
    5 => "five"))

(print
  (match-or-nil "foo"
    1 => "one"))
