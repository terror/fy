(export check check-error test)

; gives a name to code that only `fy test` runs
(macro (test name body ...)
  (add-test name
    (fn () body ...)))

; stops with an error unless a value is true, or equal to another
(macro check
  (check actual) =>
    (unless actual
      (error "the check failed"))
  (check actual expected) =>
    (let (a actual b expected)
      (unless (= a b)
        (error (describe a b)))))

; stops with an error unless some code stops with this message
(macro (check-error body message)
  (check (message-of (fn () body)) message))

(define (describe actual expected)
  "expected {(show expected)}, found {(show actual)}")

(define (message-of run)
  (try
    (begin
      (run)
      nil)
    (catch
      (Error message) => message)))

(define (show value)
  (slice (string [value]) 1 (- (length (string [value])) 1)))
