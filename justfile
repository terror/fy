set dotenv-load

default:
	just --list

alias f := fmt
alias r := run
alias t := test

all: build test clippy fmt-check

[group: 'misc']
build:
  cargo build --all

[group: 'check']
check:
 cargo check --all

[group: 'check']
ci: test clippy forbid
  cargo fmt --all -- --check
  cargo update --locked --package fy

[group: 'check']
clippy:
  cargo clippy --all --all-targets

[group: 'format']
fmt:
  cargo fmt --all

[group: 'format']
fmt-check:
  cargo fmt --all -- --check

[group: 'check']
forbid:
  ./bin/forbid

[group: 'test']
fuzz target='agree' *args:
  cargo +nightly fuzz run --sanitizer none --target `rustc -vV | sed -n 's/host: //p'` {{ target }} {{ args }}

[group: 'misc']
install:
  cargo install -f fy-cli

[group: 'dev']
install-dev-deps:
  cargo install cargo-watch

[group: 'release']
publish:
  ./bin/publish

[group: 'test']
miri:
  cargo +nightly miri test --package fy-runtime --lib

[group: 'dev']
run *args:
  cargo run --package fy-cli -- {{ args }}

[group: 'test']
soak *args:
  cargo run --release --package fy-fuzz --bin soak -- {{ args }}

[group: 'test']
test:
  cargo test --all --features jit,live,std
  cargo test --package fy-runtime

[group: 'test']
test-release-workflow:
  -git tag -d test-release
  -git push origin :test-release
  git tag test-release
  git push origin test-release

[group: 'release']
update-changelog:
  echo >> CHANGELOG.md
  git log --pretty='format:- %s' >> CHANGELOG.md

[group: 'web']
wasm:
  ./bin/wasm

[group: 'dev']
watch +COMMAND='test':
  cargo watch --clear --exec "{{COMMAND}}"

[group: 'web']
[working-directory: 'www']
web: wasm
  bun install
  bun run dev
