(export arguments exit read run running? start status stop variable)

(struct Process id)

; what was written after the program's name when it was started
(define arguments (read-arguments))

; stops the program, with 0 if it went well
(define (exit code)
  (exit-process code))

; what a started command wrote since you last asked, or `""`
(define (read process)
  (read-command process.id))

; runs a command and waits for it, giving its `status`, `output` and `error`
(define (run command & arguments input: "" folder: nil)
  (define [status output error]
    (run-command command arguments input folder))
  {status: output: error:})

; whether a started command is still going, or wrote something you haven't read
(define (running? process)
  (command-running process.id))

; starts a command and goes on without waiting for it
(define (start command & arguments input: "" folder: nil)
  (Process (start-command command arguments input folder)))

; what a started command ended with, or `nil` if it is going or was stopped
(define (status process)
  (command-status process.id))

; makes a started command end now
(define (stop process)
  (stop-command process.id))

; an environment variable, or `nil`
(define (variable name)
  (read-variable name))
