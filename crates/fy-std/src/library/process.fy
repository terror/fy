(export arguments exit run variable)

; what was written after the program's name when it was started
(define arguments (read-arguments))

; stops the program, with 0 if it went well
(define (exit code)
  (exit-process code))

; runs a command and waits for it, giving its `status`, `output` and `error`
(define (run command & arguments input: "" folder: nil)
  (define [status output error]
    (run-command command arguments input folder))
  {status: output: error:})

; an environment variable, or `nil`
(define (variable name)
  (read-variable name))
