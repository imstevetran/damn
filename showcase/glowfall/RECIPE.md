# How Glowfall was made: five Claude Code sessions, one game, from an empty folder

Glowfall was made from scratch by five Claude Code sessions working at the same
time, each on one part, while a sixth (the lead) set up the project and merged
their work. This file is the whole recipe, so you can make your own game the
same way.

## The prompt

> MAKE ME A GAME. A glowing world where friends explore together, fight shadow
> creatures and take down a boss, with music that builds when monsters close
> in. Web, iPhone, Android. Same code.

## The Damn used

Damn 0.7.0, built from commit `e519f60` of https://github.com/imstevetran/damn
(`git checkout e519f60 && cargo install --path core`). A later Damn works too;
it only has fewer gaps.

## Step 1: the lead sets up the project

In one Claude Code session, in an empty folder:

> Make a new Damn game with `damn new game glowfall`. Replace the starter's
> ball with a skeleton for five parts that will be written at the same time:
> `src/shared.dn` (the types every part shares: players, creatures, the boss,
> events, the world), and one file per part with empty hook functions and
> `todo` specs: `world.dn`, `combat.dn`, `boss.dn`, `audio.dn`, and
> `online.dn` with `server.dn` and `hud.dnx`. `src/game.dnx` runs each frame
> by calling every part's hooks in turn. Check that `damn test --target js src`
> passes, and commit it.

The skeleton it made is the first commit of this folder.

## Step 2: start the five sessions

Start five Claude Code sessions in the project, each in its own git worktree
(in the Claude desktop app: a new session with a worktree; in a terminal:
`git worktree add ../glowfall-world` and so on, then `claude` in each). Give
each one the shared brief below followed by its own part. When a session's
specs pass, merge its branch.

### The shared brief (every session)

> Glowfall is a new game being made in Damn by five Claude Code sessions at
> once; you write one part. Read `AGENTS.md` first, and Damn's guide
> (https://damnlang.org/ai.md) when you need syntax or a module. The brief the
> game fulfils: "A glowing world where friends explore together, fight shadow
> creatures and take down a boss, with music that builds when monsters close
> in. Web, iPhone, Android. Same code." Each part has its own file, whose hook
> functions `src/game.dnx` already calls; the shared types are in
> `src/shared.dn` (add a field at the end of a class if your part needs one;
> never rename or remove). Change only your own files; you may add new files
> of your own. The look: a dark world full of neon glow, all drawn in code.
> Everything is original and made in code: no downloaded audio, images or
> fonts. It must run natively, on the web and on phones; where `game.gpu()` is
> false (phones, the web's canvas) every triangle costs, so keep shapes
> simple there and use `game.plane` for big flat ground. If Damn lacks
> something, work around it in Damn, write it down in `gaps/<your part>.md`
> with a short example, and keep going. Test with `damn test --target js src`
> (everything must pass) and look at the game with
> `DAMN_GAME_CAPTURE=shot.bmp DAMN_GAME_FRAMES=90 damn run src/game.dnx`.
> Commit small and often.

### The five parts

1. **World and player** (`src/world.dn`): the ground, the light, the camera
   and moving with keys, a controller and touch.
2. **Creatures and combat** (`src/combat.dn`): shadow creatures that hunt,
   strikes, hit effects and particles, and the camera's shake.
3. **The boss** (`src/boss.dn`): an entrance, a health bar and a camera move.
4. **Music and sound** (`src/audio.dn`): an original score synthesized in
   Damn that builds when monsters are near, and sound effects. Also write a
   small Damn program that renders the score and a few effects to
   `out/score.wav` and `out/sfx.wav`.
5. **Online and phone** (`src/online.dn`, `src/server.dn`, `src/hud.dnx`):
   friends see each other through a Damn server over a WebSocket, the HUD,
   and a layout for folding phones from `screen.fold()`.

## What was added for the recording (not part of the recipe)

The sessions in the video were also told which compiler binary on that
machine to use, and where to send compiler gaps so they could be fixed in
Damn itself. Nothing else differed.

## Step 3: run it

    damn run src/game.dnx                               # a window, natively
    damn build --target web src/game.dnx -o build/web    # the web
    damn build --target flutter src/game.dnx -o build/app   # iPhone and Android
    damn run src/server.dn                              # play together
