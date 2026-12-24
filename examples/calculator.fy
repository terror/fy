(define globals {pi: 3.14159})

(define (evaluate expression scope)
  (match expression
    (when n (number? n)) => n
    (when name (symbol? name)) => (get scope (string name))
    ['let name value body] =>
      (evaluate body (put scope (string name) (evaluate value scope)))
    ['if test then otherwise] =>
      (if (= (evaluate test scope) 0)
        (evaluate otherwise scope)
        (evaluate then scope))
    [operator & operands] =>
      (apply-operator operator
        (map operands (fn (operand) (evaluate operand scope))))))

(define (apply-operator operator operands)
  (match [operator & operands]
    ['+ & numbers] => (+ & numbers)
    ['* & numbers] => (* & numbers)
    ['- a b] => (- a b)
    _ => (error "can't apply {operator} to {(length operands)} operands")))

(for (expression ['(+ 1 (* 2 3) 4)
                  '(let r 2 (* pi (* r r)))
                  '(if (- 3 3) 1 (- 10 1))])
  (print (evaluate expression globals)))

(print
  (try (evaluate '(/ 1 2) globals)
    (catch
      (Error message) => message)))
