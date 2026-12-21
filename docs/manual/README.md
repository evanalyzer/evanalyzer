# EVAnalyzer manual

The text of the EVAnalyzer documentation: what the app does and how to use
it. It lives here, next to the code, so that a change to a command and to
its page go into the same commit and a release tag pins both.

This folder only holds the content. Turning it into a website, a PDF or
anything else is decided elsewhere:

- The website (`evanalyzer/evanalyzer-doc`, Astro + Starlight) copies this
  folder at its pinned app commit before it builds and adds its own pages
  (start page, downloads, add-ons, installation, about, citation, support).
- The app embeds the pages and figures for the AI assistant's help.

## Layout

```
<section>/<page>.md     one page; its path is its web address
                        (guide/pipelines.md → /guide/pipelines/)
assets/figures/         drawn figures (SVG), cmd-<command>.svg for each
                        command's page
assets/screenshots/     screenshots of the app (lossless WebP), taken by
                        tools/screenshots/take.py
```

The website copies the folder (without this README and the LICENSE) into
its `src/content/docs`; the relative image links stay the same.

The build of `evanalyzer_llm` writes all pages into one text,
`docs/reference/llms-full.txt`, for the AI assistant. Never edit that file.

## Rules

- Plain Markdown with front matter (`title`, `description`; a command's
  page also `commands: [CELLPOSE]`, the command types it describes - the
  build stops on one the project schema doesn't know). No MDX and no
  website components: pages that need them stay in the website repo.
- Images by relative path (`../../assets/figures/cmd-blur.svg`).
- Links between pages by web address (`/commands/segmentation/watershed/`).
- `scripting/command-reference.md` is not here: the website generates it
  from `docs/reference/script_reference.md`.

## License

The documentation is licensed under the MIT License, see [LICENSE](LICENSE).
