# Packages

A package is fy code that someone shares in a git repository. `fy add` brings it into the folder you are in. You need `git` for this.

```sh
fy add https://github.com/someone/colors
```

Now `(import colors)` works in the files of that folder.

## What it changes

`fy add` writes down what it chose in `packages.fy`:

```text
{colors: {from: "https://github.com/someone/colors"
          version: "1.2.0"
          commit: "0123456789012345678901234567890123456789"}}
```

Keep this file with your code. The commit says exactly which code you get, so everyone who has the file gets the same.

The code itself goes into a folder called `.fy`, which git ignores. When you get a project that has a `packages.fy`, fetch its packages with:

```sh
fy install
```

- **A newer version**: run `fy add` with the same address again. It takes the newest version that isn't a preview such as `2.0.0-beta`.
- **A certain version**: `fy add <address> --version 1.1.0`.
- **Not any more**: `fy remove colors`.

A package can do whatever your program can, such as reading files if you import `fy/files`. Look at what you add.

## Share your own

1. Name the repository after the package, such as `colors` or `fy-colors`. Names have lowercase letters, digits and dashes.
2. Put the code in `colors.fy`. If there is more, put it in a folder called `colors`, so that `(import colors/names)` loads `colors/names.fy`. Import your own files by these full names too.
3. Give each version a tag, such as `1.0.0` or `v1.0.0`. Without any tags, people get the latest commit.

Only those files are shared. Tests and examples next to them stay in the repository.

A package can use other packages. Run `fy add` in it, and keep its `packages.fy`. If two packages need different versions of a third, `fy` says so, and the version you add yourself wins.
