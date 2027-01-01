---
title: Libraries
description: damn add for npm and PyPI packages, private packages and git repositories, imports, porting files, publishing your own
modules:
---

# Libraries

When Damn doesn't have something, run `damn add <package>` and keep
going. Don't switch to another language.

```sh
damn add date-fns          # an npm package, or name@version
damn add pypi:inflection   # a Python package from PyPI
damn add github:me/my-lib  # a git repository; also git+https://host/me/my-lib, and #branch, #tag or #commit
```

- `damn add` takes the package from the Damn registry when someone already made or ported it.
- Otherwise it fetches the package, checks that its license allows porting, and ports it to Damn on the spot.
  - The package's own tests are ported and run.
  - The output shows how to import the package and which of its functions throw.
- The package is installed in `damn_modules/` and recorded in `damn.json`.
- A port is shared for review as a pull request to the registry. `--private`, or `"share": false` in `damn.json`, keeps it local. The project's own code is never sent.
- A package with no license, or a proprietary one, can't be ported. Add another package that does the same job.
- Your own private package can be added: see below.
- A compile error saying `there's no package` gives the `damn add` to run.
- To port code yourself, use `damn port <folder>`, `damn port-js file.ts` or `damn port-py file.py`.
- `damn publish packages/my-lib` sends your own package (`@org/name`) to the registry.
- Imports:
  - `import "#/ms" as ms` imports an added package;
  - `import "./rooms.dn" as rooms` imports a file of the project;
  - `import "styles.scss"` imports a style sheet.

## Private packages and git repositories

Add a package from a git repository, a private one too, or from a folder:

```sh
damn add github:me/my-lib --private                              # a GitHub repository
damn add git@github.com:me/my-lib.git --private                  # the same, with your SSH key
damn add git+https://git.example.com/me/my-lib --private         # any other git server
damn add "github:me/my-lib#v1.2" --private                       # a branch, a tag or a commit
damn add "github:me/repo#path:packages/my-lib" --private         # one package of a repository with several
damn add "github:me/repo#main&path:packages/my-lib" --private    # both
damn add ../my-lib --private                                     # a folder
```

- **Sign-in**: `git` fetches the repository with the sign-in it already has. Damn never asks for a token or keeps one. If git can't read a private GitHub repository yet, run `gh auth login`, then `gh auth setup-git`, or use an SSH key.
- **License**: a package with no license, or `"license": "UNLICENSED"`, needs `--private`. Use it only for code that's yours, or whose owner lets you.
- **Several packages in one repository**: without `#path:`, the error lists the packages the repository holds. What a package needs from the others comes from the same repository, not from npm.
- **Sharing**: a package from a git repository or a folder is never sent to the Damn registry. An npm package is sent only if the public npm has it.
- **Where it came from**: damn.json keeps it (`"my-lib": "github:me/my-lib#main"`), without any token. `damn install` fetches it again on a computer that doesn't have it, and `damn install my-lib` takes the newest. Use git's own sign-in there too, or commit `damn_modules/`.
- **Async functions** become `async func`s that you call with `await` ([what ports](https://damnlang.org/PORT.md)).
- **Built files**: nothing is built first. When `main` in package.json names a file that isn't committed (`dist/index.js`), its source is ported instead: what `source` or tsup's `entry` names, or `src/index.ts`.
