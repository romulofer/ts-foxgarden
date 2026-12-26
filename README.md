# ts-foxgarden

JavaScript, TypeScript, HTML and CSS support for [FoxGarden](../foxgarden), as an
extension rather than as part of the editor.

It reaches the editor only through `fg-extension`, like
[`spring-foxgarden`](../spring-foxgarden) and [`kmp-foxgarden`](../kmp-foxgarden).
This checkout must sit beside `foxgarden`, which compiles it in.

HTML and CSS live here rather than in a framework extension: a Svelte
component, a Vue file and a plain page all embed them.

## What it contributes today

| Language | Extensions | Language server |
|---|---|---|
| `javascript` | `.js` `.mjs` `.cjs` `.jsx` | `typescript-language-server` |
| `typescript` | `.ts` `.mts` `.cts` | `typescript-language-server` |
| `typescriptreact` (TSX) | `.tsx` | `typescript-language-server` |
| `html` | `.html` `.htm` | `vscode-html-language-server` |
| `css` | `.css` `.pcss` `.postcss` | `vscode-css-language-server` |
| `scss`, `less` | `.scss`, `.less` | `vscode-css-language-server` |

Each has its tree-sitter grammar with the grammar crate's own highlight query
(TypeScript's follow JavaScript's, as its grammar extends it), node kinds for
sticky scroll and folding, and a file icon. TSX's id is the name the Language
Server Protocol uses, because the id is also the `languageId` a server is told a
document has. In an HTML page, `<script>` is highlighted as JavaScript and
`<style>` as CSS, and in a script the template string after `/* css */`, `/* html */`, `/* js */`,
`/* ts */` or `/* json */` as that language. Less's grammar knows only part of the language, so the
syntax errors marked there are the server's.

A second extension of this crate, `json`, brings `vscode-json-language-server` for JSON,
whose language is one of FoxGarden's common file types. The server completes, checks and
explains a file by its schema: the one it names in `$schema`, or that of `package.json`,
`tsconfig*.json`, `jsconfig*.json`, `.eslintrc.json`, Babel's and Prettier's. It downloads
schemas itself, those of the names above from schemastore.org, and takes those that
`json.schemas` in `.vscode/settings.json` names. A project without the
server is not told that it is missing.

A third one, `shell`, brings shell scripts [`bash-language-server`](https://github.com/bash-lsp/bash-language-server)
(optional too), a ▶ on the `#!` line that runs the script with the interpreter named there, and
clickable errors of Bash, dash, zsh and ksh. A file without an extension is known by its `#!`.

## Semicolons on save

Settings ▸ *Add Missing Semicolons on Save (JavaScript/TypeScript)*, off by
default, writes in the `;` that automatic semicolon insertion lets a JavaScript,
TypeScript or TSX file leave out, as Prettier's default style does: after each
statement, type alias, overload signature and class field, and after an
interface or object-type member that ends its line. It reads the syntax tree, so
no server is needed; a statement with a syntax error inside is left alone.

## Formatting

Tools ▸ *Format Document* (`Ctrl+Shift+I`) and Settings ▸ *Format on Save* run the
project's own Prettier, by its configuration, on JavaScript, TypeScript, TSX, HTML,
CSS, SCSS, JSON and YAML files, and on Svelte files where `prettier-plugin-svelte` is
installed and named in that configuration. A project uses Prettier when a
`package.json` between the file and the project's folder names it, or a `.prettierrc*`
or `prettier.config.*` is there. If it is not in `node_modules` then, FoxGarden says so
rather than format in another style. In any other project the language server formats.

A project with a `biome.json` or `biome.jsonc` (or either with a dot in front) is formatted
by its own Biome instead: JavaScript, TypeScript, TSX, CSS and JSON, with Biome 2.6 SCSS
and YAML too, and HTML and Svelte where the configuration turns `html.formatter` on. What
Biome does not format, or is told not to (`"formatter": { "enabled": false }`), is left to
Prettier or the language server.

## Linting

With Settings ▸ *Show Problems of the Project's Linter* on, the project's own ESLint
checks each JavaScript, TypeScript, TSX and Svelte file when it is opened and each time
it is saved. `Alt+Enter` offers its fixes and suggestions. It needs a configuration
(`eslint.config.*`, `.eslintrc*` or `eslintConfig` in `package.json`) and ESLint in
`node_modules`. Syntax errors are left to the editor and the language server.

Biome (2.3 or newer) checks the files of a project set up for it, unless its `linter` is
turned off; a project with both gets the problems of both. Biome reads the file on the
disk, so after a fix the file is checked again once it is saved. Its fixes are offered from
Biome 2.5 on, one at a time or all the safe ones of the file, in Svelte and HTML files those of a
`<script>` or `<style>`. A changed configuration has the open files checked again.

Tools ▸ *Run TypeScript* checks the whole project with its own `tsc` and lists what it finds in
Problems, closed files included.

## Import paths

Typing `/` inside an import's path (`import { Task } from '../'`, `export ... from`,
`require('./')`, `import('./')`, `import x = require('./')`) lists that folder,
relative to the file; a folder accepted lists what is inside it. A script's
`.ts`, `.tsx`, `.js`, `.jsx` and `.d.ts` are left out of the name unless the
file's other relative imports already spell theirs (`'./task.js'`). A name
starting with neither `./` nor `../` goes on with:

- what `paths` and `baseUrl` of the nearest `tsconfig.json` or `jsconfig.json`
  name (`@/`), with what it `extends` (`${configDir}` included), and the aliases that
  `vite.config`, `vitest.config` and `svelte.config` declare, read as text;
- the packages the `package.json`s up to the repository's root declare, and what
  each one `exports`; a `package.json`'s own `imports` (`#lib/`);
- Node's modules (`node:fs`), in JavaScript and where Node's types are.

Stylesheets get the same in `@import`, `@use`, `@forward` and `url(...)`,
relative even without `./`; SCSS's `@use` leaves out `.scss`. Ctrl+Space
inside such a string lists the folder too. No server is needed.

`Alt+Enter` on an import of a package the project does not have offers *Search npm for …*, which
asks npm's registry when you pick it and writes the package into `package.json`. The install is
yours to run.

## Auto-import

Completing a name another file exports writes its `import` too. The name goes in
at once; the `import` follows when the server answers, and the caret stays where
you are typing. Needs the TypeScript server, 6 and older or 7.

## Typing HTML

Tags, attributes and attribute values are listed from the first character
typed, by `vscode-html-language-server`; an accepted attribute goes on to its
values. Typing `<div>` writes `</div>` after the caret, and `</` completes the
innermost open tag, or goes past its end tag when that is already there. The `=` of
an attribute writes its quotes. Those need no server. Void elements (`<br>`) are left
alone. Without the server, HTML's own tags and attributes, and entities (`&nbsp;`),
are listed all the same.

An Emmet abbreviation (`ul>li.item*3`, `form>input:email`, `p>lorem10`) shows what it
stands for as it is typed, and `Tab` writes it, the caret in the first place left
empty. A word that is only a tag's name (`table`) is one too. CSS's abbreviations
(`m10`) are not known.

## Typing JSX

The same goes for `.js`, `.jsx` and `.tsx`, fragments (`<>`) and components
(`<Menu.Item>`) included, with the TypeScript server: the tags from the first
letter, the attributes a component or an element takes, and the values the
server knows. In a `className` the file's own names are listed, dashes included.
The type arguments of `useState<Order>()` are not taken for a tag, and those of a
component (`<List<Order>>`) do not keep it from being closed. Emmet writes
`className` and `htmlFor` here, and a capitalized word is a component only where the
file names it elsewhere.

## Language servers

None is bundled; they are npm packages. Settings ▸ Language Servers… installs each
with `npm ci` from a lock file of this extension (`crates/ts/src/servers`), which
pins every package by hash; the HTML, the CSS and the JSON server come together.
FoxGarden takes the one in the project's `node_modules/.bin`, else the installed
one, else one on `PATH`; a path set in that dialog wins over all. In a project:

```sh
npm install --save-dev typescript typescript-language-server   # JavaScript and TypeScript up to 6
npm install --save-dev typescript                              # TypeScript 7
npm install --save-dev vscode-langservers-extracted            # HTML, CSS and JSON
```

The JavaScript/TypeScript server follows the TypeScript the project is built
with (`node_modules/typescript/package.json`):

- **TypeScript 7 or newer** is a native compiler with no `tsserver.js`, so
  `typescript-language-server` cannot run on it. The project's own
  `node_modules/.bin/tsc --lsp --stdio` is the server instead.
- **TypeScript 6 and older** run `typescript-language-server`, pointed at the
  project's `tsserver.js` so the types match the version the project uses.
- With no TypeScript in the project, the `typescript-language-server` installed in
  Settings (which brings a TypeScript 6), else the one from `PATH`.
- A configured path to `tsc` or `tsgo` is started as the native server.

Version 7's server does not send errors by itself; FoxGarden asks it for them, in
the open files, after each edit.

## New projects

Node, React and Svelte, each in TypeScript. A new `.tsx` or `.jsx` in a React project and a new
`.svelte` start as a component (a page or a layout in SvelteKit's routes).

## Running a script

A project with a `package.json` gets a `node` build tool with no compile step. A
▶ beside a top-level `if (require.main === module)` (CommonJS) or
`if (import.meta.main)` (ES modules, Node 24.2+) runs the file with `node` from
`PATH`. TypeScript files run too, on Node's own type stripping (on by default
from 22.18). A project that also has a `pom.xml` or a Gradle build keeps that
build tool; the first one registered wins. Files and tests run in a folder with no
`package.json` too, and Run ▸ Run File runs a file that has no such guard (JSX only
in a Bun project).

Run ▸ Run Project (`Ctrl+F5`) runs the project's `dev` script, else its `start`,
else its `serve`, through its package manager. In a workspace whose root has none
of them it runs the only member that has one; where several do, Run ▸ Edit
Configurations… ▸ New ▸ Task offers each in turn.

Each script of the `package.json` is a task in the command palette (`npm: build`,
`yarn: dev`, `bun: test`), run in the project root with the package manager the
lockfile names (`pnpm-lock.yaml`, `yarn.lock`, `bun.lock`/`bun.lockb`), else the
one the `packageManager` field pins, else npm. A project whose package manager is
Bun runs its files with `bun`, which runs TypeScript on its own.

## Running tests

In a test file (`*.test.*`, `*.spec.*`, `*_test.*`, or under `test`, `tests` or
`__tests__`) a ▶ sits beside each `describe`/`suite` and each `test`/`it` with a
literal name (`.only` too; `.skip` and `.each` get none). A click runs just that
group or test with the runner the project declares: Vitest (`vitest run`), Jest,
Bun's own in a Bun project, else `node --test`. A project's
`node_modules/.bin` binary is used when present, else `npx --no-install`. The
output goes to the build panel, and the run ends with a pass/fail summary of the
report the runner is asked to write beside its console output (JUnit XML from
Vitest, Node and Bun; Jest's `--json`), in the system's temporary directory. A
failed test's row jumps to the first frame of its stack inside the project, not
in `node_modules`. "Rerun Failed Tests" runs those of the file again by their
names; `node --test` goes by a test's own name too, so a test of the same name
in another group runs with it, and a test inside another (`t.test`) is run by
the outer one.

```sh
# Against real runners: one folder for each of vitest, jest and playwright, with its node_modules
FOXGARDEN_TEST_RUNNERS=<dir> cargo test real_runner -- --ignored
```

## Debugging

Debug on a ▶, a test, an open file or a `package.json` script (`F5` runs `dev` under the
debugger where that is what running the project runs) uses Microsoft's
[`vscode-js-debug`](https://github.com/microsoft/vscode-js-debug), which FoxGarden downloads
the first time (pinned by its SHA-256; Settings ▸ External Tools… shows and removes it).
Breakpoints take conditions, hit counts and log messages, in JavaScript and, by its source
maps, in TypeScript; a pause on exceptions takes the uncaught ones or all.

Every `node` of the run is debugged, those that the program starts included: a small script
(`debug_preload.js`, loaded through `NODE_OPTIONS`) opens each one's inspector on a free
port of this computer and tells the editor which. Bun, `.svelte` files and code that runs in
the browser are not debugged.

## Not here yet

Indented `.sass`, and a debugger or tests (bats) for shell scripts.

## Development

```sh
cargo test --workspace
```

The servers are exercised end to end by `#[ignore]`d tests in `foxgarden`
(`FOXGARDEN_NODE_MODULES=<a node_modules with the servers> cargo test -p foxgarden
--bin foxgarden -- --ignored typescript css_completion html_completion markup_test`).
