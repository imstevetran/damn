---
title: Libraries
description: damn add for npm and PyPI packages, imports, porting files, publishing your own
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
- The package is installed in `elysium_modules/` and recorded in `damn.json`.
- A port is shared for review as a pull request to the registry. `--private`, or `"share": false` in `damn.json`, keeps it local. The project's own code is never sent.
- A package with no license, or a proprietary one, can't be ported. Add another package that does the same job.
- Your own private package can be added:
  - a private repository is fetched by `git` itself, with the sign-in git already has. Damn never asks for a token or keeps one;
  - one package of a repository with several is `"github:me/repo#path:packages/name"`, or `"#main&path:packages/name"` with a branch, tag or commit. The other packages it needs come from the same repository;
  - a package with no license, or `"license": "UNLICENSED"`, needs `--private`, and is ported for this project only;
  - a package from a git repository or a folder is never shared.
- A compile error saying `there's no package` gives the `damn add` to run.
- To port code yourself, use `damn port <folder>`, `damn port-js file.ts` or `damn port-py file.py`.
- `damn publish packages/my-lib` sends your own package (`@org/name`) to the registry.
- Imports:
  - `import "#/ms" as ms` imports an added package;
  - `import "./rooms.dn" as rooms` imports a file of the project;
  - `import "styles.scss"` imports a style sheet.
