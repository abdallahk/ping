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

## Rust crates

The binary is linked with the crates listed in `Cargo.lock`: clap, serde, serde_json, sha2, ctrlc and libc, and the crates they use. Each is under the licence its own source gives, as crates.io serves it.
