//! New projects in TypeScript: a program for Node, and pages in React and in
//! Svelte built by Vite, each the smallest that runs, tests its types and builds.

use std::path::PathBuf;

use fg_extension::{LocalizedText, ScaffoldContribution, ScaffoldSpec};

use crate::{NODE_TOOL, TYPESCRIPT};

const REACT: &str = "react";
const SVELTE: &str = "svelte";

const GITIGNORE: &str = "node_modules\ndist\n*.log\n*.local\n";

const NODE_PACKAGE: &str = r#"{
  "name": "%NAME%",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "start": "node src/index.ts",
    "test": "node --test",
    "check": "tsc --noEmit"
  },
  "devDependencies": {
    "@types/node": "^24.0.0",
    "typescript": "~7.1.2"
  }
}
"#;

const NODE_CONFIG: &str = r#"{
  "compilerOptions": {
    "target": "es2023",
    "lib": ["ES2023"],
    "types": ["node"],
    "module": "nodenext",
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true,
    "allowImportingTsExtensions": true,
    "verbatimModuleSyntax": true,
    "erasableSyntaxOnly": true
  },
  "include": ["src"]
}
"#;

const NODE_INDEX: &str = r#"import { greeting } from './greeting.ts'

console.log(greeting('world'))
"#;

const NODE_GREETING: &str = r#"export function greeting(name: string): string {
  return `Hello, ${name}!`
}
"#;

const NODE_TEST: &str = r#"import assert from 'node:assert/strict'
import { test } from 'node:test'

import { greeting } from './greeting.ts'

test('greets by name', () => {
  assert.equal(greeting('Ana'), 'Hello, Ana!')
})
"#;

const REACT_PACKAGE: &str = r#"{
  "name": "%NAME%",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "tsc --noEmit && vite build",
    "preview": "vite preview"
  },
  "dependencies": {
    "react": "^19.3.1",
    "react-dom": "^19.3.1"
  },
  "devDependencies": {
    "@types/react": "^19.3.4",
    "@types/react-dom": "^19.3.0",
    "@vitejs/plugin-react": "^6.3.1",
    "typescript": "~7.1.2",
    "vite": "^8.4.5"
  }
}
"#;

const REACT_CONFIG: &str = r#"{
  "compilerOptions": {
    "target": "es2023",
    "lib": ["ES2023", "DOM"],
    "types": ["vite/client"],
    "module": "esnext",
    "moduleResolution": "bundler",
    "jsx": "react-jsx",
    "strict": true,
    "noEmit": true,
    "skipLibCheck": true,
    "allowImportingTsExtensions": true,
    "verbatimModuleSyntax": true
  },
  "include": ["src", "vite.config.ts"]
}
"#;

const REACT_VITE: &str = r#"import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [react()],
})
"#;

const REACT_MAIN: &str = r#"import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'

import App from './App.tsx'
import './app.css'

createRoot(document.getElementById('app')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
"#;

const REACT_APP: &str = r#"import { useState } from 'react'

export default function App() {
  const [count, setCount] = useState(0)

  return (
    <main>
      <h1>%NAME%</h1>
      <button type="button" onClick={() => setCount(count + 1)}>
        Clicked {count} times
      </button>
    </main>
  )
}
"#;

const SVELTE_PACKAGE: &str = r#"{
  "name": "%NAME%",
  "version": "0.1.0",
  "private": true,
  "type": "module",
  "scripts": {
    "dev": "vite",
    "build": "vite build",
    "preview": "vite preview",
    "check": "svelte-check --tsconfig ./tsconfig.json"
  },
  "devDependencies": {
    "@sveltejs/vite-plugin-svelte": "^7.3.3",
    "@tsconfig/svelte": "^5.0.9",
    "svelte": "^5.62.0",
    "svelte-check": "^4.8.1",
    "typescript": "~6.0.3",
    "vite": "^8.4.5"
  }
}
"#;

const SVELTE_TYPESCRIPT: &str = r#"{
  "extends": "@tsconfig/svelte/tsconfig.json",
  "compilerOptions": {
    "target": "es2023",
    "module": "esnext",
    "types": ["svelte", "vite/client"],
    "strict": true,
    "noEmit": true
  },
  "include": ["src/**/*.ts", "src/**/*.svelte", "vite.config.ts"]
}
"#;

const SVELTE_CONFIG: &str = r#"/** @type {import("@sveltejs/vite-plugin-svelte").SvelteConfig} */
export default {}
"#;

const SVELTE_VITE: &str = r#"import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

export default defineConfig({
  plugins: [svelte()],
})
"#;

const SVELTE_MAIN: &str = r#"import { mount } from 'svelte'

import App from './App.svelte'
import './app.css'

export default mount(App, { target: document.getElementById('app')! })
"#;

const SVELTE_APP: &str = r#"<script lang="ts">
  let count = $state(0)
</script>

<main>
  <h1>%NAME%</h1>
  <button type="button" onclick={() => (count += 1)}>
    Clicked {count} times
  </button>
</main>
"#;

const PAGE: &str = r#"<!doctype html>
<html lang="en">
  <head>
    <meta charset="UTF-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1.0" />
    <title>%NAME%</title>
  </head>
  <body>
    <div id="app"></div>
    <script type="module" src="/src/%MAIN%"></script>
  </body>
</html>
"#;

const STYLES: &str = r#":root {
  color-scheme: light dark;
  font-family: system-ui, sans-serif;
}

main {
  max-width: 40rem;
  margin: 4rem auto;
  text-align: center;
}
"#;

pub(crate) fn contributions() -> Vec<ScaffoldContribution> {
    [("", ""), (REACT, "React (Vite)"), (SVELTE, "Svelte (Vite)")].map(|(id, name)| scaffold(id, name)).into()
}

fn scaffold(template_id: &str, template_name: &str) -> ScaffoldContribution {
    ScaffoldContribution {
        build_tool_id: NODE_TOOL.to_string(),
        language_id: TYPESCRIPT.to_string(),
        template_id: template_id.to_string(),
        template_name: template_name.to_string(),
        has_namespace: false,
        runtime_versions: Vec::new(),
        notes: vec![
            LocalizedText::new("pt-BR", "Antes de executar, rode `npm install` na pasta do projeto. Requer Node 22.18 ou mais novo."),
            LocalizedText::new("en-US", "Run `npm install` in the project's folder before the first run. Needs Node 22.18 or newer."),
        ],
        runtime_label: Vec::new(),
    }
}

pub(crate) fn files(spec: &ScaffoldSpec) -> Option<Vec<(PathBuf, String)>> {
    if spec.build_tool_id != NODE_TOOL || spec.language_id != TYPESCRIPT {
        return None;
    }
    let mut files = match spec.template_id.as_str() {
        "" => vec![
            ("package.json", NODE_PACKAGE),
            ("tsconfig.json", NODE_CONFIG),
            ("src/index.ts", NODE_INDEX),
            ("src/greeting.ts", NODE_GREETING),
            ("src/greeting.test.ts", NODE_TEST),
        ],
        REACT => vec![
            ("package.json", REACT_PACKAGE),
            ("tsconfig.json", REACT_CONFIG),
            ("vite.config.ts", REACT_VITE),
            ("index.html", PAGE),
            ("src/main.tsx", REACT_MAIN),
            ("src/App.tsx", REACT_APP),
            ("src/app.css", STYLES),
        ],
        SVELTE => vec![
            ("package.json", SVELTE_PACKAGE),
            ("tsconfig.json", SVELTE_TYPESCRIPT),
            ("svelte.config.js", SVELTE_CONFIG),
            ("vite.config.ts", SVELTE_VITE),
            ("index.html", PAGE),
            ("src/main.ts", SVELTE_MAIN),
            ("src/App.svelte", SVELTE_APP),
            ("src/app.css", STYLES),
        ],
        _ => return None,
    };
    files.push((".gitignore", GITIGNORE));
    let main = if spec.template_id == REACT { "main.tsx" } else { "main.ts" };
    let written = files.into_iter().map(|(path, text)| {
        let name = if path == "package.json" { package_name(&spec.name) } else { shown_name(&spec.name) };
        (PathBuf::from(path), text.replace("%MAIN%", main).replace("%NAME%", &name))
    });
    Some(written.collect())
}

/// A package's name takes no capitals, no spaces and little else.
fn package_name(name: &str) -> String {
    let allowed = |c: char| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' };
    let name: String = name.trim().chars().map(allowed).collect();
    let name = name.trim_matches(['-', '_']);
    if name.is_empty() { "app".to_string() } else { name.to_string() }
}

/// The name as text of a page, where these would mean something.
fn shown_name(name: &str) -> String {
    name.trim().chars().filter(|c| !matches!(c, '<' | '>' | '{' | '}' | '&')).collect()
}

#[cfg(test)]
#[path = "scaffold_test.rs"]
mod scaffold_test;
