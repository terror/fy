(export
  acos
  asin
  atan
  atan2
  clamp
  cos
  e
  exp
  log
  pi
  power
  sign
  sin
  sum
  tan)

(define pi 3.141592653589793)

(define e 2.718281828459045)

; the angle with this cosine
(define (acos n)
  (float-acos n))

; the angle with this sine
(define (asin n)
  (float-asin n))

; the angle with this tangent
(define (atan n)
  (float-atan n 1))

; the angle of the point at `x` and `y`
(define (atan2 y x)
  (float-atan y x))

; the closest number that is at least `low` and at most `high`
(define (clamp n low high)
  (max low (min n high)))

; the cosine of an angle
(define (cos angle)
  (float-cos angle))

; `e` to the power of a number
(define (exp n)
  (float-exp n))

; the natural logarithm, or the one for another `base:`
(define (log n base: nil)
  (if (nil? base)
    (float-log n)
    (/ (float-log n) (float-log base))))

; a number multiplied by itself, exact for whole numbers
(define (power base exponent)
  (if (and (integer? base) (integer? exponent) (>= exponent 0))
    (let loop (base base exponent exponent result 1)
      (cond
        (= exponent 0) => result
        (= exponent 1) => (* result base)
        else =>
          (loop
            (* base base)
            (div exponent 2)
            (if (= (mod exponent 2) 1) (* result base) result))))
    (float-power base exponent)))

; 1, 0 or -1
(define (sign n)
  (cond
    (> n 0) => 1
    (< n 0) => -1
    else => 0))

; the sine of an angle
(define (sin angle)
  (float-sin angle))

; all numbers of a list added up
(define (sum list)
  (fold list 0 +))

; the tangent of an angle
(define (tan angle)
  (float-tan angle))
