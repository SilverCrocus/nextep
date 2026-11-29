# Fonts

Bundled into the app (see `index.html` and the `@font-face` rules at the top
of `styles.css`), so nothing is fetched from Google at runtime.

| File | Family | Used for | Licence |
|---|---|---|---|
| `bricolage-grotesque-latin*.woff2` | Bricolage Grotesque, weights 600–800 | Headings | `OFL-bricolagegrotesque.txt` |
| `figtree-latin*.woff2` | Figtree, weights 400–700 | Text | `OFL-figtree.txt` |
| `jetbrains-mono-latin.woff2` | JetBrains Mono, weights 500–600 | Episode codes, dates, match % | `OFL-jetbrainsmono.txt` |

All three are under the SIL Open Font License 1.1. The woff2 files are the
Latin and Latin Extended subsets served by Google Fonts; other scripts fall
back to the system font.
