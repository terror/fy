## fy

[![release](https://img.shields.io/github/release/terror/fy.svg?label=release&style=flat&labelColor=1d1d1d&color=424242&logo=github)](https://github.com/terror/fy/releases/latest)
[![crates.io](https://img.shields.io/crates/v/fy.svg?style=flat&labelColor=1d1d1d&color=424242&logo=rust)](https://crates.io/crates/fy)
[![build](https://img.shields.io/github/actions/workflow/status/terror/fy/ci.yaml?branch=master&style=flat&labelColor=1d1d1d&color=424242&logo=GitHub%20Actions&logoColor=white&label=build)](https://github.com/terror/fy/actions/workflows/ci.yaml)
[![downloads](https://img.shields.io/github/downloads/terror/fy/total.svg?style=flat&labelColor=1d1d1d&color=424242)](https://github.com/terror/fy/releases)

**fy** is a lisp that lives inside your Rust programs.

> [!WARNING]
> **fy is early pre-alpha and will change a lot, with no backward compatibility before 1.0.**
> **Do not use it in production.**

## Installation

`fy` should run on any system, including Linux, MacOS, and Windows.

To use it from a Rust program, add the library with
[cargo](https://doc.rust-lang.org/cargo/index.html), the Rust package manager:

```bash
cargo add fy
```

The easiest way to install the `fy` command is also by using cargo:

```bash
cargo install fy-cli
```

Otherwise, see below for the complete package list:

#### Cross-platform

<table>
  <thead>
    <tr>
      <th>Package Manager</th>
      <th>Package</th>
      <th>Command</th>
    </tr>
  </thead>
  <tbody>
    <tr>
      <td><a href=https://www.rust-lang.org>Cargo</a></td>
      <td><a href=https://crates.io/crates/fy-cli>fy-cli</a></td>
      <td><code>cargo install fy-cli</code></td>
    </tr>
    <tr>
      <td><a href=https://brew.sh>Homebrew</a></td>
      <td><a href=https://github.com/terror/homebrew-tap>terror/tap/fy</a></td>
      <td><code>brew install terror/tap/fy</code></td>
    </tr>
  </tbody>
</table>

### Pre-built binaries

Pre-built binaries for Linux, MacOS, and Windows can be found on
[the releases page](https://github.com/terror/fy/releases).

### Coding agents

Give your agent this, and it learns fy from the [skill](skills/fy/SKILL.md) in
this repository:

```text
Set up fy from https://github.com/terror/fy and read its skill, skills/fy/SKILL.md.
```
