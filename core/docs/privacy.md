---
title: "Privacy"
description: "What damnlang.org and the damn command send over the network, and what they do not."
---

# Privacy

Last updated: December 31, 2026.

## This website

damnlang.org counts visits with [PostHog](https://posthog.com/privacy), to
see which pages people read, where they came from and what they click. It
sets no cookies and stores no id on your device, so each visit counts on
its own, and it doesn't record your screen. Like any web service, PostHog's
servers in the United States receive your IP address and browser details
with each request.

The site is hosted on [GitHub Pages](https://docs.github.com/en/pages/getting-started-with-github-pages/what-is-github-pages#data-collection),
which logs visitors' IP addresses for security. Every request passes through
[Cloudflare](https://www.cloudflare.com/privacypolicy/) on the way, which
sees your IP address and the page you asked for; we've turned off its log of
each request. The fonts come from Google Fonts. A content blocker that stops any of these doesn't break the
pages.

The site has no accounts, no ads and no forms.

## The damn command

The compiler has no analytics: it doesn't report what you build or run. It
goes online for what you ask it to do. `damn add` fetches a package from
the registry, npm, PyPI or a git repository you name, and some builds download the platform's own
libraries.

When `damn add` ports a library, it also sends that port to the public
registry as a pull request, from the GitHub account your computer is signed
in to. The pull request is public. It contains the ported package only,
never your project's code. `damn add --private`, or `"share": false` in
`damn.json`, keeps the port on your computer.

A package from a git repository or a folder is never sent, and an npm package
is sent only if the public npm has it. Git fetches a private repository with
the sign-in it already has: Damn never asks for a token, and never writes one
down.

## Questions

Ask in [Discussions](https://github.com/imstevetran/damn/discussions), or
see [Contact](/contact.html) for a private way to report a security problem.
