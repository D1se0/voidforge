# VoidForge site
Vite + React + Framer Motion. `npm ci && npm run dev`. Checks: `npm test`, then after `BASE_PATH=/voidforge/ npm run build`: `npm run check:links|check:visual|check:a11y` (needs `npx playwright install chromium`).
`BASE_PATH` (default `/`) and `VITE_REPO_URL` are set by `.github/workflows/pages.yml`. Facts live in `src/data/content.ts`; update it with each release.
Deployed with GitHub Pages (Actions mode).

