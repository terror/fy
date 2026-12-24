(define defaults
  {host: "localhost"
   port: 8080
   verbose: true
   log: {level: "info" path: r"C:\logs"}})

(define config
  {& defaults
   port: 80
   verbose: false
   log: (with defaults.log level: "debug")})

(define (connect host port: retries: 3)
  "{host}:{port} ({retries} retries)")

(print (connect config.host & {port: config.port}))
(print (get config "verbose" true) (get config "missing" "none"))
(print config.log.level config.log.path)
(print (keys config))
