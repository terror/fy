# Work with an agent

Coding agents tend to write fy as if it were Scheme or Clojure. The [skill](https://github.com/terror/fy/tree/master/skills/fy) tells them what is different, and how to run, check and test what they write. Give yours this to start:

```text
Set up fy from https://github.com/terror/fy and read its skill, skills/fy/SKILL.md.
```

## Keep it

To have the skill in every session, put the folder where your agent looks for skills. For Claude Code, that is `~/.claude/skills`, or `.claude/skills` inside a project.

```sh
git clone --depth 1 https://github.com/terror/fy
mkdir -p ~/.claude/skills
cp -r fy/skills/fy ~/.claude/skills/
```

fy still changes a lot, so copy it again when you update.

## What it covers

- the way from an empty folder to a program with tests
- what to write, next to what people coming from other lisps try first
- mistakes that are easy to make
- running scripts from Rust, lending them your structs and setting limits

Every example in it is tested on each change, like the ones here.
