(import host/bug)

(define (fly time x y)
  (update! bug.charge + (+ 0.006 (* 0.05 bug.sees bug.charge)))
  (when (> bug.charge 1)
    (bug.flash)
    (set! bug.charge 0)))
