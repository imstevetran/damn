---
title: Libraries
description: elysium add for npm and PyPI packages, imports, porting files, publishing your own
modules:
---

# Libraries

When Elysium doesn't have something, run `elysium add <package>` and keep
going. Don't switch to another language.

```sh
elysium add date-fns          # an npm package, or name@version
elysium add pypi:inflection   # a Python package from PyPI
```

- `elysium add` takes the package from the Elysium registry when someone already made or ported it.
- Otherwise it fetches the package, checks that its license allows porting, and ports it to Elysium on the spot.
  - The package's own tests are ported and run.
  - The output shows how to import the package and which of its functions throw.
- The package is installed in `elysium_modules/` and recorded in `elysium.json`.
- A port is shared for review as a pull request to the registry. `--private`, or `"share": false` in `elysium.json`, keeps it local. The project's own code is never sent.
- A package with no license, or a proprietary one, can't be ported. Add another package that does the same job.
- A compile error saying `there's no package` gives the `elysium add` to run.
- To port code yourself, use `elysium port <folder>`, `elysium port-js file.ts` or `elysium port-py file.py`.
- `elysium publish packages/my-lib` sends your own package (`@org/name`) to the registry.
- Imports:
  - `import "#/ms" as ms` imports an added package;
  - `import "./rooms.ely" as rooms` imports a file of the project;
  - `import "styles.scss"` imports a style sheet.
