# How Glowfall was made: five Claude Code sessions, one game, from an empty folder

Glowfall was made from scratch by five Claude Code sessions working at the same
time, each on one part, while a sixth (the lead) set up the project and merged
their work. This file is the whole recipe, so you can make your own game the
same way.

## The prompt

> Make me a mobile online RPG I'd actually want to play.
> A dusk-lit island where friends drop in together. Tap to move, swipe to
> dodge, hold to charge a strike. Shadow creatures hunt in packs at night and
> scatter at dawn. What they drop changes how you fight. Once a night the
> ground cracks open and a boss climbs out, and everyone online has to bring
> it down together.
> The music follows the danger: calm while you explore, drums when they close
> in, everything at once for the boss.
> Web, iPhone, Android and foldables, from one codebase. No engine, no asset
> store. Go.

The prompt is also the spec: every sentence of it works in the finished game.

## The Damn used

Damn 0.7.0, built from commit `e519f60` of https://github.com/imstevetran/damn
(`git checkout e519f60 && cargo install --path core`). A later Damn works too;
it only has fewer gaps.

## Step 1: the lead sets up the project

In one Claude Code session, in an empty folder, give it the prompt above and:

> Make a new Damn game with `damn new game glowfall`. Replace the starter's
> ball with a skeleton for five parts that will be written at the same time:
> `src/shared.dn` (the types every part shares: players with what they're
> doing (where they go, dodge, charge, strike) and what their drops do,
> creatures, drops, the boss, events, the time of day, the world), and one
> file per part with empty hook functions and `todo` specs, one for each
> sentence of the prompt it owns: `world.dn`, `combat.dn`, `boss.dn`,
> `audio.dn`, and `online.dn` with `server.dn` and `hud.dnx`. Keep each
> part's rules (what the server must run for everyone: the time of day, the
> creatures, the drops, the boss) in a `rules` hook apart from its drawing.
> `src/game.dnx` runs each frame by calling every part's hooks, and runs the
> rules itself only when it plays alone; `src/server.dn` runs the same rules
> for everyone. Check that `damn test --target js src` passes, and commit it.

The skeleton it made is the first commits of this folder.

## Step 2: start the five sessions

Start five Claude Code sessions in the project, each in its own git worktree
(in the Claude desktop app: a new session with a worktree; in a terminal:
`git worktree add ../glowfall-world` and so on, then `claude` in each). Give
each one the shared brief below followed by its own part. When a session's
specs pass, merge its branch.

### The shared brief (every session)

> Glowfall is a new game being made in Damn by five Claude Code sessions at
> once; you write one part. Read `AGENTS.md` first, and Damn's guide
> (https://damnlang.org/ai.md) when you need syntax or a module. The game's
> spec is `RECIPE.md`'s prompt: every sentence of it must work in the
> finished game, and your part owns the sentences named below. Each part has
> its own file, whose hook functions `src/game.dnx` already calls; rules that
> the server runs for everyone go in your `rules` hook, drawing elsewhere.
> The shared types are in `src/shared.dn` (add a field at the end of a class
> if your part needs one; never rename or remove). Change only your own
> files; you may add new files of your own. The look: a dusk-lit island,
> dark and glowing, all drawn in code. Everything is original and made in
> code: no downloaded audio, images or fonts, no engine. It must run
> natively, on the web, on phones and on foldables; where `game.gpu()` is
> false (phones, the web's canvas) every triangle costs, so keep shapes
> simple there and use `game.plane` for big flat ground. If Damn lacks
> something, work around it in Damn, write it down in `gaps/<your part>.md`
> with a short example, and keep going. Test with `damn test --target js src`
> (everything must pass) and look at the game with
> `DAMN_GAME_CAPTURE=shot.bmp DAMN_GAME_FRAMES=90 damn run src/game.dnx`.
> Commit small and often.

### The five parts

1. **The island and day and night** (`src/world.dn`): "A dusk-lit island
   where friends drop in together. Tap to move, swipe to dodge, hold to
   charge a strike." A dusk-lit island with a light cycle from dusk to night
   to dawn, the camera, and the controls (touch first; keys and a controller
   too).
2. **Creatures, combat and drops** (`src/combat.dn`): "Shadow creatures hunt
   in packs at night and scatter at dawn. What they drop changes how you
   fight." Packs that hunt at night and scatter at dawn, strikes with weight
   (a charged strike hits harder), hit effects and particles, and drops that
   change how you fight.
3. **The shared boss** (`src/boss.dn`): "Once a night the ground cracks open
   and a boss climbs out, and everyone online has to bring it down
   together." Its health is in the world the server shares; an entrance, a
   health bar and a camera move.
4. **The score and sound** (`src/audio.dn`): "The music follows the danger:
   calm while you explore, drums when they close in, everything at once for
   the boss." Synthesized in Damn, plus sound effects; no downloaded audio.
   Also write a small Damn program that renders the score and a few effects
   to `out/score.wav` and `out/sfx.wav`.
5. **Online and phone** (`src/online.dn`, `src/server.dn`, `src/hud.dnx`):
   "friends drop in together", "everyone online", "Web, iPhone, Android and
   foldables, from one codebase." Friends drop in and see each other through
   a Damn server over a WebSocket (the server runs every part's `rules`), the
   HUD, and a layout for folding phones from `screen.fold()`.

## What was added for the recording (not part of the recipe)

The sessions in the video were also told which compiler binary on that
machine to use, and where to send compiler gaps so they could be fixed in
Damn itself. Nothing else differed.

## Step 3: run it

    damn run src/game.dnx                               # a window, natively
    damn build --target web src/game.dnx -o build/web    # the web
    damn build --target flutter src/game.dnx -o build/app   # iPhone and Android
    damn run src/server.dn                              # play together
