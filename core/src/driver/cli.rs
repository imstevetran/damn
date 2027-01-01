use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "damn", version, about = "Damn, a programming language (damn-lang): one language for every platform (the elysium command is the same program)", after_help = super::new_project::IDENTITY)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Build a Damn source file
    Build {
        /// The .dn or .dnx source file (default: the project's entry, in damn.json)
        file: Option<PathBuf>,
        /// Output file path (default: a.out)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Target environment for stub resolution (default: local)
        #[arg(long, default_value = "local")]
        env: String,
        /// What to build for: native (default), web, js, dart, flutter, ios, android, xcode, compose, wasm32 (`damn targets` lists them)
        #[arg(long, default_value = "native")]
        target: String,
        /// A build to ship: optimized, without symbols or debug info, obfuscated where the target can be
        #[arg(long)]
        release: bool,
        /// Put a web page's source maps, with your source, next to the page (to show the source on purpose)
        #[arg(long)]
        source_maps: bool,
        /// --target arduino: the board, as arduino-cli names it (default esp32:esp32:esp32; `arduino-cli board listall` lists them)
        #[arg(long)]
        board: Option<String>,
        /// --target web: screens at real paths (example.com/house/3), whatever damn.json says
        #[arg(long, conflicts_with = "hash")]
        paths: bool,
        /// --target web: screens in the address's hash (example.com/#/house/3), whatever damn.json says
        #[arg(long)]
        hash: bool,
        /// --target web: the folder the site is served from, such as /docs/ (with --paths; damn.json's ui.browser.base)
        #[arg(long)]
        base: Option<String>,
    },
    /// Run a Damn source file (compile and execute)
    Run {
        /// The .dn or .dnx source file (default: the project's entry, in damn.json)
        file: Option<PathBuf>,
        /// Target environment for stub resolution (default: local)
        #[arg(long, default_value = "local")]
        env: String,
        /// What to run on: native (default), js (Node), dart, flutter, ios, android
        #[arg(long, default_value = "native")]
        target: String,
        /// Save every state change of a Flutter app to this file, for a test
        /// to replay with `elysiumReplay(...)`
        #[arg(long, value_name = "FILE")]
        record: Option<PathBuf>,
        /// --target arduino: the board, as arduino-cli names it (esp32:esp32:esp32), or `host` to run the sketch on this computer with simulated pins
        #[arg(long)]
        board: Option<String>,
        /// --target arduino: the port the board is plugged into (`arduino-cli board list` shows it)
        #[arg(long)]
        port: Option<String>,
        /// Arguments for the program, after `--` (`damn run app.dn -- notes.txt -v`); it reads them with `env.args()`
        #[arg(last = true)]
        args: Vec<String>,
    },
    /// Get a library into the project, now: from the Damn registry, or by porting the npm package of that name when its license allows (then shared for review unless --private)
    Add {
        /// The package: `name` or `name@version` (an npm name works), `pypi:name` for a Python package, `github:owner/repo` or `git+https://host/owner/repo` (then `#ref`, `#path:packages/name` or `#ref&path:packages/name`) for a git repository, or a package folder
        package: String,
        /// Keep the port in this project: don't share it for review. Your own package without a license can be added this way too
        #[arg(long)]
        private: bool,
        /// Port it again even if it's there
        #[arg(long)]
        force: bool,
    },
    /// Send a package that `damn add` ported to the Damn registry for review (a pull request with only that package)
    Share {
        /// The package's name in damn_modules/
        name: String,
    },
    /// Start a project: app, web, game, cli, server or service (`damn new game my-game`), or one from the template gallery (`damn new games platformer my-game`; `damn new --list` shows them)
    New {
        /// What to make: app (iOS, Android, desktop, web), web, game, cli, server or service; or a category of templates (games)
        kind: Option<String>,
        /// The project's name, which is also its folder (or, after a category, the template)
        name: Option<String>,
        /// After a category and a template: the project's name
        project: Option<String>,
        /// Show the template gallery (all of it, or a category's)
        #[arg(long)]
        list: bool,
        /// Make it in this folder instead
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Tell AI coding agents to write Damn here: AGENTS.md (the guide), a Damn skill (Cursor, Claude Code, Codex), and each agent's own file (Claude Code, Gemini, Copilot, Cursor, Windsurf, Cline, Kiro, Amazon Q, Continue, Junie, Aider), keeping what's already in them
    Agents {
        /// The project folder (default: here)
        dir: Option<PathBuf>,
        /// Write every agent tool's file (Cursor, Windsurf, Kiro...), not only the ones the project has
        #[arg(long)]
        all: bool,
        /// Teach the agents of this whole computer what Damn is, in any folder: a small skill in your own ~/.agents, ~/.claude and ~/.cursor
        #[arg(long, conflicts_with_all = ["dir", "all"])]
        everywhere: bool,
    },
    /// Empty Damn's build cache, to free disk space (the next build of each program takes longer, as the cache fills again)
    Clean,
    /// Build, serve and rebuild on every save; the page reloads itself
    Dev {
        /// The .dn or .dnx source file (default: the project's entry, in damn.json)
        file: Option<PathBuf>,
        /// Target environment for stub resolution (default: local)
        #[arg(long, default_value = "local")]
        env: String,
        /// What to run on: web (default)
        #[arg(long, default_value = "web")]
        target: String,
    },
    /// Draw a picture of the program, as Mermaid (GitHub, VS Code and most
    /// docs tools draw it): `flow` (a function's flow chart), `calls` (which
    /// function calls which), `modules` (which file imports which), `data`
    /// (a UML class diagram) or `infra` (servers, jobs, hosts, files and
    /// devices it uses). `-o chart.html` writes a page that shows it,
    /// `-o chart.md` a Markdown block
    Diagram {
        /// flow, calls, modules, data or infra
        kind: String,
        /// The program's entry file (.dn or .dnx)
        file: PathBuf,
        /// For `flow`: the function (`grade`, or `Room.area` for a method); main by default
        #[arg(long)]
        func: Option<String>,
        /// Write it to this file (.mmd, .md or .html) instead of printing it
        #[arg(short, long)]
        out: Option<PathBuf>,
    },
    /// What a device has: `damn hardware Esp32S3` prints its profile
    /// (what it inherits included, and where each figure comes from).
    /// With no name, the profiles and the hardware kinds there are. Give the
    /// program's file to include the profiles and kinds it declares or imports
    Hardware {
        /// A profile (`Esp32S3`, `RaspberryPi5`, or one the program declares)
        name: Option<String>,
        /// The program's entry file, for its own profiles and kinds
        #[arg(long)]
        file: Option<PathBuf>,
    },
    /// Where things run: with no file, each standard module on each
    /// platform; with a program's file or a package's folder, the platforms
    /// it runs on and the calls that stop it on the others
    Compat {
        /// A program's entry file, or a package's folder
        path: Option<PathBuf>,
        /// Print the table as docs/COMPAT.md has it
        #[arg(long)]
        markdown: bool,
    },
    /// Serve the Language Server Protocol on stdin and stdout, so an
    /// editor marks Damn's problems as you type
    Lsp,
    /// Serve the Model Context Protocol on stdin and stdout, so a coding
    /// agent can check, run, test and build Damn, add packages and look
    /// things up (`claude mcp add damn -- damn mcp`)
    Mcp {
        /// The project folder (default: the current folder)
        #[arg(long)]
        root: Option<PathBuf>,
    },
    /// What a change touches: from git, the functions, methods, components
    /// and types whose lines changed, everything that uses them (through
    /// the calls, across files) and the specs to run. A line per file, or
    /// `--format json`
    Impact {
        /// Files or folders (default: the current folder)
        paths: Vec<PathBuf>,
        /// Compare with this commit (default HEAD: what is not committed)
        #[arg(long, default_value = "HEAD")]
        since: String,
        /// short (a line per file) or json
        #[arg(long, default_value = "short")]
        format: String,
    },
    /// Damn in a few kilobytes: with no topic, the language on one
    /// screen, the mistakes models make most and the topics; with a topic
    /// (sql, components, game, ...), its short guide and its functions;
    /// with any other word, what the reference says about it
    Guide {
        /// A topic, or a module, function, view or keyword to look up
        topic: Vec<String>,
        /// List the topics
        #[arg(long)]
        list: bool,
    },
    /// Type-check without compiling: files or folders (every .dn and
    /// .dnx in them), each problem with its place and a fix where there is
    /// one. `--format short` gives one line per problem and `--format json`
    /// a record, for a coding agent to read
    Check {
        /// The .dn or .dnx files, or folders of them
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Target environment for stub resolution (default: local)
        #[arg(long, default_value = "local")]
        env: String,
        /// How problems are written: human (with the line shown), short (`file:line:column: message`) or json
        #[arg(long, default_value = "human")]
        format: String,
    },
    /// Lay out Damn files the one way (indentation and blank lines;
    /// only whitespace changes). Files or folders; the current folder by default
    Fmt {
        paths: Vec<PathBuf>,
        /// Change nothing: list the files that aren't formatted, and fail if any
        #[arg(long)]
        check: bool,
    },
    /// Highlight a Damn source file with syntax coloring
    Highlight {
        /// Path to the .dn or .dnx source file
        file: PathBuf,
        /// Output format (ansi, html)
        #[arg(long, default_value = "ansi")]
        format: String,
        /// Output file (default: stdout for ansi, file for html)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Lint a Damn source file
    Lint {
        /// Path to the .dn or .dnx source file
        file: PathBuf,
        /// Output format (text, json)
        #[arg(long, default_value = "text")]
        format: String,
    },
    /// Generate HTML CSS for syntax highlighting
    HighlightCss,
    /// List the targets `build --target` and `run --target` take
    Targets,
    /// Launch the interactive REPL (Read-Eval-Print Loop)
    Repl,
    /// Generate Markdown documentation from a source file
    Doc {
        /// Path to the .dn source file
        file: PathBuf,
        /// Output file (default: stdout)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Generate a dependency graph (DOT or JSON) from a source file
    DepGraph {
        /// Path to the .dn source file
        file: PathBuf,
        /// Output format (dot, json)
        #[arg(long, default_value = "dot")]
        format: String,
        /// Output file (default: stdout)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Generate test stubs from a source file
    GenTest {
        /// Path to the .dn source file
        file: PathBuf,
        /// Output file (default: stdout)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Run spec-driven tests (transform spec/feat/expect into runtime assertions)
    Test {
        /// A .dn or .dnx file, or a folder of them (default: the folder of the project's entry, or src/)
        path: Option<PathBuf>,
        /// Run tests without executing (just type-check and show spec structure)
        #[arg(long)]
        dry_run: bool,
        /// Target environment for stub resolution (default: test)
        #[arg(long, default_value = "test")]
        env: String,
        /// What to run the tests on: js (default, Node), dart, or native (compiled through Rust)
        #[arg(long, default_value = "js")]
        target: String,
        /// Run only the spec files a change can affect: those changed, and
        /// those that import a changed file (directly or through others),
        /// by git since a commit (HEAD when none is given: what isn't committed)
        #[arg(long, num_args = 0..=1, default_missing_value = "HEAD", value_name = "COMMIT")]
        changed: Option<String>,
    },
    /// Update package dependencies to latest compatible versions
    Update {
        /// Target package (omit to check all dependencies)
        package: Option<String>,
        /// Apply updates to damn.json (default: dry-run / list only)
        #[arg(short, long)]
        apply: bool,
        /// Update to latest version (ignores constraint range)
        #[arg(long)]
        latest: bool,
        /// Force downgrade if latest is lower than current
        #[arg(long)]
        force: bool,
    },
    /// Migrate Damn source files — automatically update syntax to the latest dialect
    Migrate {
        /// Path to a .dn source file or directory (default: recursive scan)
        file: Option<PathBuf>,
        /// Skip files that are already up-to-date
        #[arg(long)]
        check: bool,
        /// Only show what would change, don't write anything
        #[arg(long)]
        dry_run: bool,
        /// Force migration even for patterns marked as "requires manual review"
        #[arg(long)]
        force: bool,
    },
    /// Port a JavaScript package (a folder with package.json) or a Python
    /// package (pyproject.toml, setup.py or setup.cfg) to Damn exactly,
    /// with its tests: the result runs with no edits by hand.
    Port {
        /// The package's folder
        dir: PathBuf,
        /// Where to write the port (default: `<name>_ely` beside the package)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Port a TypeScript or JavaScript file to Damn (.dn).
    /// .jsx / .tsx files are automatically written as .dnx.
    PortJs {
        /// Path to the .ts or .js source file
        file: PathBuf,
        /// Output file (default: stdout)
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Language override (typescript, javascript) — auto-detected from extension by default
        #[arg(long)]
        lang: Option<String>,
    },
    /// Port a Python file to Damn (.dn). A `test_*.py` file's tests
    /// (pytest) become `spec` blocks.
    PortPy {
        /// Path to the .py source file
        file: PathBuf,
        /// Output file (default: stdout)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Scaffold a new package directory in packages/
    Init {
        /// Package name (e.g. "my-pkg")
        name: String,
        /// Package description
        #[arg(long)]
        description: Option<String>,
        /// Package version (default: 0.1.0)
        #[arg(long, default_value = "0.1.0")]
        version: String,
        /// Package author
        #[arg(long)]
        author: Option<String>,
        /// Package repository URL
        #[arg(long)]
        repository: Option<String>,
    },
    /// Install package dependencies from the dpm registry
    Install {
        /// Package name to install (omit to install all dependencies from damn.json)
        package: Option<String>,
    },
    /// Publish a package to the dpm registry
    Publish {
        /// Path to the package directory (default: current directory)
        path: Option<PathBuf>,
    },
    /// The registry's own tools: its automated reviewer and its merge driver
    #[command(subcommand)]
    Registry(RegistryCommand),
    /// When Damn itself is wrong: keep a small program that shows it and file
    /// the issue (new), work around it with `// damn-bug: <id>` comments,
    /// see when a Damn update fixes it (check), or fix it in Damn (contribute)
    #[command(subcommand)]
    Bug(BugCommand),
}

#[derive(Subcommand)]
pub enum BugCommand {
    /// Keep a small program that shows the bug, with what it should print, in
    /// damn-bugs/<id>/, and write the issue to file (the user files it)
    New {
        /// The program (.dn or .dnx), as small as still shows the bug
        file: PathBuf,
        /// What it should print (\n between lines)
        #[arg(long)]
        expect: Option<String>,
        /// A file with what it should print
        #[arg(long)]
        expect_file: Option<PathBuf>,
        /// The issue's title (default: the file's name)
        #[arg(long)]
        title: Option<String>,
        /// Where it goes wrong: js, native or dart
        #[arg(long, default_value = "js")]
        target: String,
    },
    /// Record the issue a kept bug was filed as
    Link {
        /// The bug's id (its folder in damn-bugs/)
        id: String,
        /// The issue's address
        url: String,
    },
    /// The kept bugs and the places marked `damn-bug: <id>` that work around them
    List,
    /// Run each kept program on the Damn installed now: fixed ones, and the
    /// workarounds to take out
    Check {
        /// Only this bug
        id: Option<String>,
    },
    /// How to fix a kept bug in Damn itself, with its program as the test
    Contribute {
        /// The bug's id
        id: String,
    },
}

#[derive(Subcommand)]
pub enum RegistryCommand {
    /// Review a pull request to the registry (checked out at its head): merge, a person, or change
    Review {
        /// The registry checkout
        #[arg(default_value = ".")]
        dir: PathBuf,
        /// The branch it goes into
        #[arg(long, default_value = "origin/main")]
        base: String,
        /// Who opened the pull request (their GitHub login)
        #[arg(long)]
        author: String,
        /// Also run the package's own tests (only where nothing can be written)
        #[arg(long)]
        run_tests: bool,
        /// Write the review as JSON here
        #[arg(long)]
        json: Option<PathBuf>,
        /// Write the review as a pull request comment here
        #[arg(long)]
        markdown: Option<PathBuf>,
    },
    /// git's merge driver for registry.json (`%O %A %B`): both sides' additions go in
    MergeIndex { base: PathBuf, ours: PathBuf, theirs: PathBuf },
}
