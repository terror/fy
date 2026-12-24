(import host/bug)

(define (fly time x y)
  (define phase (- (* time 2.5) (/ bug.x 14)))
  (set! bug.glow (max 0.05 (sin phase))))
