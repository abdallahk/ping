# Third-party notices

Highlevel is under the MIT licence (see [LICENSE](LICENSE)). The binary also carries work of others, each under its own licence:

## The shadcn Laravel starter kits

The files under `src/gen/kit/shell/` are copies of the shell of the php-react starter kit (its layouts, header, sidebar, user menu, pages and types), from [shadcn/laravel-starter-kits](https://github.com/shadcn/laravel-starter-kits). Highlevel writes them into Go and Rust apps, so that every language has the same shell. They are under the MIT licence:

```
The MIT License (MIT)

Copyright (c) 2026 shadcn
Copyright (c) Laravel Holdings Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

## Lucide

`src/icons/lucide.txt` holds the names and shapes of the icons of [lucide-react](https://lucide.dev) 0.475.0, under the ISC licence. Its text is in [`src/icons/lucide.LICENSE`](src/icons/lucide.LICENSE).

## Simple Icons, and the marks of others

`src/console/marks.js` holds the marks the console draws for the stacks and the agents it names (PHP, Go, Rust, Laravel, Claude, Cursor, OpenCode and GitHub), as [Simple Icons](https://simpleicons.org) 16.40.0 draws them. Simple Icons' data is under CC0 1.0. Two of the marks are under licences of their own, [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/):

- the PHP logo, by Colin Viebrock, from [php.net](https://www.php.net/download-logos.php);
- the Rust logo, by the Rust Foundation, as its [media guide](https://www.rust-lang.org/policies/media-guide) gives it.

Every mark is its owner's trademark, used to name what it stands for. None of them says its owner endorses Highlevel.

## Rust crates

The binary is linked with the crates listed in `Cargo.lock`: clap, serde, serde_json, sha2, ctrlc and libc, and the crates they use. Each is under the licence its own source gives, as crates.io serves it.

## The packages the features follow

The features of the module catalogue (`src/modules/`) follow the design of Laravel packages: what each does, and how, such as [spatie/laravel-activitylog](https://github.com/spatie/laravel-activitylog) for the activity log and [bavix/laravel-wallet](https://github.com/bavix/laravel-wallet) for wallets. None of their code is carried: each feature is written from nothing as Highlevel entries. They are credited, with their licences, in [the module docs](docs/modules.md#credits), in each feature's `module.json` and on its page in the console.
