(define secret 7)

(let loop (guesses 1)
  (define line (read-line))
  (if (nil? line)
    (print "You ran out of guesses. It was {secret}.")
    (begin
      (define guess (parse-number line))
      (cond
        (< guess secret) =>
          (begin
            (print "{guess} is too low")
            (loop (+ guesses 1)))
        (> guess secret) =>
          (begin
            (print "{guess} is too high")
            (loop (+ guesses 1)))
        else => (print "{guess} is right, in {guesses} guesses")))))
