use {
  executable_path::executable_path,
  indoc::indoc,
  pretty_assertions::assert_eq,
  std::{
    ffi::OsStr,
    fs::{self, File},
    io,
    path::{MAIN_SEPARATOR, Path},
    process::{Command, Stdio},
    str, thread,
    time::Duration,
  },
  tempfile::TempDir,
};

struct Test {
  arguments: Vec<String>,
  stderr: String,
  stdin: Stdio,
  stdout: String,
  tempdir: TempDir,
}

impl Test {
  fn argument(mut self, argument: &str) -> Self {
    self.arguments.push(argument.into());
    self
  }

  #[track_caller]
  fn assert_file(self, path: &str, contents: &str) -> Self {
    assert_eq!(
      fs::read_to_string(self.tempdir.path().join(path)).unwrap(),
      contents
    );

    self
  }

  #[track_caller]
  fn failure(self) -> Self {
    self.status(1)
  }

  fn new() -> Self {
    Self::with_tempdir(TempDir::new().unwrap())
  }

  #[track_caller]
  fn status(self, code: i32) -> Self {
    let output = Command::new(executable_path("fy"))
      .args(&self.arguments)
      .current_dir(self.tempdir.path())
      .env_remove("RUST_BACKTRACE")
      .stdin(self.stdin)
      .output()
      .unwrap();

    assert_eq!(str::from_utf8(&output.stderr).unwrap(), self.stderr);
    assert_eq!(str::from_utf8(&output.stdout).unwrap(), self.stdout);
    assert_eq!(output.status.code(), Some(code));

    Self::with_tempdir(self.tempdir)
  }

  fn stderr(self, stderr: &str) -> Self {
    Self {
      stderr: stderr.into(),
      ..self
    }
  }

  fn stdin(self, stdin: impl Into<Stdio>) -> Self {
    Self {
      stdin: stdin.into(),
      ..self
    }
  }

  fn stdout(self, stdout: &str) -> Self {
    Self {
      stdout: stdout.into(),
      ..self
    }
  }

  #[track_caller]
  fn success(self) -> Self {
    self.status(0)
  }

  fn with_tempdir(tempdir: TempDir) -> Self {
    Self {
      arguments: Vec::new(),
      stderr: String::new(),
      stdin: Stdio::null(),
      stdout: String::new(),
      tempdir,
    }
  }

  fn write(self, path: &str, contents: &str) -> Self {
    fs::write(self.tempdir.path().join(path), contents).unwrap();
    self
  }
}

#[test]
fn arguments() {
  Test::new()
    .write("foo.fy", "(import fy/process) (print process.arguments)")
    .argument("foo.fy")
    .argument("bar")
    .argument("--")
    .argument("--baz")
    .stdout("[\"bar\" \"--baz\"]\n")
    .success();
}

#[test]
fn attach() {
  let tempdir = TempDir::new().unwrap();

  let path = tempdir.path().join("foo");

  let stdin = tempdir.path().join("stdin");

  fs::write(
    tempdir.path().join("foo.fy"),
    "(define go true) (while go (sleep 0.01)) (print \"foo\")",
  )
  .unwrap();

  fs::write(&stdin, "go\n(set! go false)\n").unwrap();

  let program = Command::new(executable_path("fy"))
    .args(["foo.fy", "--live", "foo"])
    .current_dir(tempdir.path())
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .spawn()
    .unwrap();

  while !fs::read_to_string(&path).is_ok_and(|text| text.ends_with('\n')) {
    thread::sleep(Duration::from_millis(10));
  }

  Test::with_tempdir(tempdir)
    .argument("attach")
    .argument("foo")
    .stdin(File::open(stdin).unwrap())
    .stdout("true\n")
    .success();

  let output = program.wait_with_output().unwrap();

  assert_eq!(str::from_utf8(&output.stdout).unwrap(), "foo\n");
  assert!(output.status.success());
  assert!(!path.exists());
}

#[test]
fn clear_and_sleep() {
  Test::new()
    .write("foo.fy", "(clear) (sleep 0) (print \"foo\")")
    .argument("foo.fy")
    .stdout("foo\n")
    .success();
}

#[test]
fn documentation_runs() {
  let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");

  let pages = ["docs/start", "docs/language", "docs/reference"]
    .iter()
    .flat_map(|directory| fs::read_dir(root.join(directory)).unwrap())
    .map(|entry| entry.unwrap().path())
    .chain([root.join("skills/fy/SKILL.md")])
    .map(|path| fs::read_to_string(path).unwrap());

  for page in pages {
    let page = page.replace("\r\n", "\n");

    for block in page.split("```fy\n").skip(1) {
      let (source, rest) = block.split_once("```\n").unwrap();

      let expected = rest
        .strip_prefix("\n```output\n")
        .map_or("", |output| output.split_once("```").unwrap().0);

      let tempdir = TempDir::new().unwrap();

      fs::write(tempdir.path().join("foo.fy"), source).unwrap();

      let output = Command::new(executable_path("fy"))
        .arg("foo.fy")
        .current_dir(tempdir.path())
        .output()
        .unwrap();

      let actual = [&output.stdout, &output.stderr]
        .into_iter()
        .flat_map(|stream| {
          str::from_utf8(stream).unwrap().split_inclusive('\n')
        })
        .take_while(|line| !line.contains('╭'))
        .collect::<String>();

      assert_eq!(actual, expected, "{source}");
    }
  }
}

#[test]
fn examples_have_no_problems() {
  let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");

  for entry in fs::read_dir(examples).unwrap() {
    let path = entry.unwrap().path();

    if path.extension() != Some(OsStr::new("fy")) {
      continue;
    }

    let output = Command::new(executable_path("fy"))
      .args(["check", path.to_str().unwrap()])
      .output()
      .unwrap();

    assert_eq!(str::from_utf8(&output.stderr).unwrap(), "", "{path:?}");
    assert!(output.status.success(), "{path:?}");
  }
}

#[test]
fn examples_are_formatted() {
  let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");

  for entry in fs::read_dir(examples).unwrap() {
    let path = entry.unwrap().path();

    if path.extension() != Some(OsStr::new("fy")) {
      continue;
    }

    let source = fs::read_to_string(&path).unwrap().replace("\r\n", "\n");

    assert_eq!(
      fy_syntax::format(path.to_str().unwrap(), &source).unwrap(),
      source
    );
  }
}

#[test]
fn examples_run() {
  let root = Path::new(env!("CARGO_MANIFEST_DIR"));

  for entry in fs::read_dir(root.join("tests/examples")).unwrap() {
    let path = entry.unwrap().path();

    let example = root
      .join("../../examples")
      .join(path.file_name().unwrap())
      .with_extension("fy");

    let stdin = File::open(example.with_extension("txt"))
      .map_or_else(|_| Stdio::null(), Stdio::from);

    Test::new()
      .argument(example.to_str().unwrap())
      .stdin(stdin)
      .stdout(&fs::read_to_string(path).unwrap())
      .success();
  }
}

#[test]
fn check() {
  Test::new()
    .write("foo.fy", "(fn () (let (foo 1) 2))\n")
    .argument("check")
    .argument("foo.fy")
    .stderr(indoc! {"
      warning: `foo` is never used [unused-variable]
         ╭─[ foo.fy:1:14 ]
         │
       1 │ (fn () (let (foo 1) 2))
         │              ─┬─  
         │               ╰─── `foo` is never used
      ───╯
    "})
    .success()
    .write("foo.fy", "(print bar)\n")
    .argument("check")
    .argument("foo.fy")
    .stderr(indoc! {"
      error: `bar` is not defined
         ╭─[ foo.fy:1:8 ]
         │
       1 │ (print bar)
         │        ─┬─  
         │         ╰─── `bar` is not defined
      ───╯
    "})
    .failure();
}

#[test]
fn check_folder() {
  Test::new()
    .write("bar.fy", "(bar)\n")
    .write("baz", "(baz)\n")
    .write("foo.fy", "(foo)\n")
    .argument("check")
    .argument("--define")
    .argument("bar,foo")
    .argument(".")
    .success()
    .argument("check")
    .argument("--define")
    .argument("bar")
    .argument(".")
    .stderr(indoc! {"
      error: `foo` is not defined
         ╭─[ foo.fy:1:2 ]
         │
       1 │ (foo)
         │  ─┬─  
         │   ╰─── `foo` is not defined
      ───╯
    "})
    .failure();
}

#[test]
fn check_lint_levels() {
  Test::new()
    .write("foo.fy", "(fn () (let (foo 1) 2))\n")
    .argument("check")
    .argument("--deny")
    .argument("all")
    .argument("foo.fy")
    .stderr(indoc! {"
      error: `foo` is never used [unused-variable]
         ╭─[ foo.fy:1:14 ]
         │
       1 │ (fn () (let (foo 1) 2))
         │              ─┬─  
         │               ╰─── `foo` is never used
      ───╯
    "})
    .failure()
    .argument("check")
    .argument("--deny")
    .argument("all")
    .argument("--allow")
    .argument("unused-variable")
    .argument("foo.fy")
    .success();
}

#[test]
fn fmt() {
  Test::new()
    .write("foo.fy", "( foo )")
    .argument("fmt")
    .argument("--check")
    .argument("foo.fy")
    .stderr("error: `foo.fy` is not formatted\n")
    .failure()
    .argument("fmt")
    .argument("foo.fy")
    .success()
    .assert_file("foo.fy", "(foo)\n")
    .argument("fmt")
    .argument("--check")
    .argument("foo.fy")
    .success();
}

#[test]
fn fmt_folder() {
  Test::new()
    .write("bar.fy", "( bar )")
    .write("baz", "( baz )")
    .write("foo.fy", "( foo )")
    .argument("fmt")
    .argument(".")
    .success()
    .assert_file("bar.fy", "(bar)\n")
    .assert_file("baz", "( baz )")
    .assert_file("foo.fy", "(foo)\n");
}

#[test]
fn fmt_reports_every_file() {
  Test::new()
    .write("foo.fy", "( foo )")
    .write("bar.fy", "( bar )")
    .argument("fmt")
    .argument("--check")
    .argument("foo.fy")
    .argument("bar.fy")
    .stderr(indoc! {"
      error: `foo.fy` is not formatted
      error: `bar.fy` is not formatted
    "})
    .failure();
}

#[test]
fn fmt_syntax_error() {
  Test::new()
    .write(
      "foo.fy",
      indoc! {"
        (foo
          bar(1))
      "},
    )
    .argument("fmt")
    .argument("foo.fy")
    .stderr(indoc! {"
      error: calls are written `(bar ...)`
         ╭─[ foo.fy:2:3 ]
         │
       2 │   bar(1))
         │   ─┬─  
         │    ╰─── calls are written `(bar ...)`
      ───╯
    "})
    .failure();
}

#[test]
fn import_errors() {
  let tempdir = TempDir::new().unwrap();

  fs::write(tempdir.path().join("bar.fy"), b"\xff").unwrap();

  Test::with_tempdir(tempdir)
    .write("foo.fy", "(import bar)")
    .argument("foo.fy")
    .stderr(indoc! {"
      error: module `bar` can't be read: stream did not contain valid UTF-8
         ╭─[ foo.fy:1:9 ]
         │
       1 │ (import bar)
         │         ─┬─  
         │          ╰─── module `bar` can't be read: stream did not contain valid UTF-8
      ───╯
    "})
    .failure();
}

#[test]
fn macro_errors() {
  Test::new()
    .write(
      "foo.fy",
      indoc! {"
        (macro (foo) bar)
        (macro (baz) (foo))
        (baz)
      "},
    )
    .argument("foo.fy")
    .stderr(indoc! {"
      error: `bar` is not defined
         ╭─[ foo.fy:3:1 ]
         │
       3 │ (baz)
         │ ──┬──  
         │   ╰──── `bar` is not defined
         │ 
         │ note 1: in the expansion of `foo`
         │ 
         │ note 2: in the expansion of `baz`
      ───╯
    "})
    .failure();
}

#[test]
fn repl() {
  let tempdir = TempDir::new().unwrap();

  let stdin = tempdir.path().join("stdin");

  fs::write(
    &stdin,
    indoc! {"
      (define y nil)
      (define (f x)
        (print \"foo\")
        (+ x y))
      (+ 1 (f 2))
      x
      :stack
      :frame 1
      :frame 9
      :load foo.fy
      :retry 0
      (set! y nil)
      (f 1)
      :return (* x 7)
      (f 1)
      :abort
      :retry
      :foo
      :quit
      1
    "},
  )
  .unwrap();

  Test::with_tempdir(tempdir)
    .write("foo.fy", "(define y 4)")
    .stdin(File::open(stdin).unwrap())
    .stdout(indoc! {"
      foo
      paused in `f` at repl:3:3, try `:help`
      2
      * 0 `f` at repl:3:3
            x = 2
        1 top level at repl:1:6
      foo
      7
      foo
      paused in `f` at repl:3:3, try `:help`
      7
      foo
      paused in `f` at repl:3:3, try `:help`
    "})
    .stderr(indoc! {"
      error: expected number, found nil
         ╭─[ repl:3:3 ]
         │
       3 │   (+ x y))
         │   ───┬───  
         │      ╰───── expected number, found nil
         │ 
         │ note: in `f`, reached from repl:1:6
      ───╯
      error: there is no call 9
      error: expected number, found nil
         ╭─[ repl:3:3 ]
         │
       3 │   (+ x y))
         │   ───┬───  
         │      ╰───── expected number, found nil
         │ 
         │ note: in `f`, reached from repl:1:1
      ───╯
      error: expected number, found nil
         ╭─[ repl:3:3 ]
         │
       3 │   (+ x y))
         │   ───┬───  
         │      ╰───── expected number, found nil
         │ 
         │ note: in `f`, reached from repl:1:1
      ───╯
      error: nothing is paused
      error: unknown command `:foo`, try `:help`
    "})
    .success();
}

#[test]
fn repl_without_output() {
  #[track_caller]
  fn case(line: &str) {
    let tempdir = TempDir::new().unwrap();

    let stdin = tempdir.path().join("stdin");

    fs::write(&stdin, format!("{line}\n")).unwrap();

    let (reader, writer) = io::pipe().unwrap();

    drop(reader);

    let output = Command::new(executable_path("fy"))
      .stdin(File::open(stdin).unwrap())
      .stdout(writer)
      .stderr(Stdio::piped())
      .output()
      .unwrap();

    assert_eq!(str::from_utf8(&output.stderr).unwrap(), "");
    assert!(output.status.success());
  }

  case("1");
  case(":help");
}

#[test]
fn replay() {
  let tempdir = TempDir::new().unwrap();

  let input = tempdir.path().join("input");

  let commands = tempdir.path().join("commands");

  fs::write(&input, "bar\n").unwrap();

  fs::write(
    &commands,
    indoc! {"
      x
      (set! x 5)
      :stack
      :back 2
      (+ total 1)
      :goto 1
      :step
      :retry
    "},
  )
  .unwrap();

  Test::with_tempdir(tempdir)
    .write(
      "foo.fy",
      indoc! {"
        (define total 1)
        (define (f x)
          (sleep 0)
          (set! total (+ total x)))
        (f 2)
        (print total)
        (f (read-line))
      "},
    )
    .argument("foo.fy")
    .argument("--record")
    .argument("foo")
    .stdin(File::open(input).unwrap())
    .stdout("3\n")
    .stderr(indoc! {"
      error: expected number, found string
         ╭─[ foo.fy:4:15 ]
         │
       4 │   (set! total (+ total x)))
         │               ─────┬─────  
         │                    ╰─────── expected number, found string
         │ 
         │ note: in `f`, reached from foo.fy:7:1
      ───╯
    "})
    .failure()
    .argument("replay")
    .argument("foo")
    .stdin(File::open(commands).unwrap())
    .stdout(indoc! {"
      step 11 of 11, `f` at foo.fy:4:18
      4 │   (set! total (+ total x)))
      \"bar\"
      * 0 `f` at foo.fy:4:18
            x = 5
        1 top level at foo.fy:7:1
      step 9 of 11, top level at foo.fy:7:2
      7 │ (f (read-line))
      4
      step 1 of 11, top level at foo.fy:1:15
      1 │ (define total 1)
      step 2 of 11, top level at foo.fy:2:1
      2 │ (define (f x)
    "})
    .stderr(indoc! {"
      error: expected number, found string
         ╭─[ foo.fy:4:15 ]
         │
       4 │   (set! total (+ total x)))
         │               ─────┬─────  
         │                    ╰─────── expected number, found string
         │ 
         │ note: in `f`, reached from foo.fy:7:1
      ───╯
      error: a recording can't change
    "})
    .success();
}

#[cfg(unix)]
#[test]
fn replay_of_interrupted_run() {
  use io::{BufRead, BufReader};

  let tempdir = TempDir::new().unwrap();

  fs::write(
    tempdir.path().join("foo.fy"),
    "(print \"foo\")\n(while true nil)",
  )
  .unwrap();

  let mut program = Command::new(executable_path("fy"))
    .args(["foo.fy", "--record", "foo"])
    .current_dir(tempdir.path())
    .stdin(Stdio::null())
    .stderr(Stdio::piped())
    .stdout(Stdio::piped())
    .spawn()
    .unwrap();

  let mut line = String::new();

  BufReader::new(program.stdout.take().unwrap())
    .read_line(&mut line)
    .unwrap();

  assert_eq!(line, "foo\n");

  let status = Command::new("kill")
    .args(["-INT", &program.id().to_string()])
    .status()
    .unwrap();

  assert!(status.success());

  let output = program.wait_with_output().unwrap();

  assert_eq!(
    str::from_utf8(&output.stderr).unwrap(),
    "error: interrupted\n"
  );
  assert_eq!(output.status.code(), Some(1));

  let commands = tempdir.path().join("commands");

  fs::write(&commands, ":goto 1\n").unwrap();

  let output = Command::new(executable_path("fy"))
    .args(["replay", "foo"])
    .current_dir(tempdir.path())
    .stdin(File::open(commands).unwrap())
    .output()
    .unwrap();

  assert_eq!(
    str::from_utf8(&output.stderr).unwrap(),
    "error: interrupted\n"
  );

  let stdout = str::from_utf8(&output.stdout).unwrap();

  let total = stdout.split([' ', ',']).nth(3).unwrap();

  assert_eq!(
    stdout.replace(total, "bar"),
    indoc! {"
      step bar of bar, top level at foo.fy:2:8
      2 │ (while true nil)
      step 1 of bar, top level at foo.fy:1:2
      1 │ (print \"foo\")
    "}
  );
}

#[test]
fn replay_of_nothing() {
  Test::new()
    .write("foo", "")
    .argument("replay")
    .argument("foo")
    .stderr("error: nothing ran in this recording\n")
    .failure();
}

#[test]
fn run() {
  Test::new()
    .write("foo.fy", "(import bar) (print (bar.baz 1) \"foo\")")
    .write("bar.fy", "(define (baz x) [x]) (export baz)")
    .argument("foo.fy")
    .stdout("[1] foo\n")
    .success();
}

#[test]
fn run_error() {
  Test::new()
    .write(
      "foo.fy",
      indoc! {"
        (define (foo x)
          (+ x nil))
        (foo 1)
      "},
    )
    .argument("foo.fy")
    .stderr(indoc! {"
      error: expected number, found nil
         ╭─[ foo.fy:2:3 ]
         │
       2 │   (+ x nil))
         │   ────┬────  
         │       ╰────── expected number, found nil
         │ 
         │ note: in `foo`, reached from foo.fy:3:1
      ───╯
    "})
    .failure();
}

#[test]
fn tests() {
  fn path(text: &str) -> String {
    text.replace("foo/foo.fy", &format!("foo{MAIN_SEPARATOR}foo.fy"))
  }

  let tempdir = TempDir::new().unwrap();

  fs::create_dir(tempdir.path().join("foo")).unwrap();

  Test::with_tempdir(tempdir)
    .write("bar.fy", "(define bar 1) (export bar)")
    .write("baz.fy", "(print \"baz\")")
    .write(
      "foo/foo.fy",
      indoc! {"
        (import fy/test only: [check test])
        (import bar)

        (define (double x) (* x 2))

        (test \"doubles\"
          (check (double bar.bar) 2))
        (test \"adds\"
          (check (+ 1 1) 3))
      "},
    )
    .argument("test")
    .stdout(&path(indoc! {"
      pass foo/foo.fy doubles
      fail foo/foo.fy adds
      1 passed, 1 failed
    "}))
    .stderr(&path(indoc! {"
      error: expected 3, found 2
         ╭─[ foo/foo.fy:9:3 ]
         │
       9 │   (check (+ 1 1) 3))
         │   ────────┬────────  
         │           ╰────────── expected 3, found 2
      ───╯
    "}))
    .failure();
}

#[test]
fn tests_do_nothing_when_run() {
  Test::new()
    .write(
      "foo.fy",
      "(import fy/test) (test.test \"bar\" (error \"baz\")) (print \"foo\")",
    )
    .argument("foo.fy")
    .stdout("foo\n")
    .success();
}

#[test]
fn tests_of_broken_files() {
  Test::new()
    .write("foo.fy", "(import fy/test")
    .argument("test")
    .stdout("0 passed, 1 failed\n")
    .stderr(indoc! {"
      error: `(` is never closed
         ╭─[ foo.fy:1:1 ]
         │
       1 │ (import fy/test
         │ ┬  
         │ ╰── `(` is never closed
      ───╯
    "})
    .failure();
}
