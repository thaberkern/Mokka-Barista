use std::collections::HashSet;

use mokkabarista_core::{
    model::{
        AdminOverview, AdminUserSummary, AppInfo, AppKind, CreatedApiToken, McpAuditEntry,
        ShareEntry, ShareTargetKind, SpaceInfo, TokensListResponse, UserAccount,
    },
    notes::{NoteDetail, NoteFoldersOverview, NoteSummary},
    tasks::{TaskItem, TaskListsOverview},
    wopi::{WopiSessionResponse, is_supported_office_file},
};

use crate::{
    MeInfo, SearchIndexStatus, SearchResponse, ShareTargets, SharedItem,
    dav_client::DavEntry,
    i18n::{AdminTexts, Lang, Texts, admin_t, browser_text, t},
};

mod browser;
pub(crate) mod icons;
pub mod notes;
pub mod tasks;
pub use browser::render_trash_html;

// Farbschema „Harbor Mint“ (übernommen aus StockHarbor, docs/BRAND.md dort).
// Semantische Tokens; Dark Mode tauscht nur die Werte. Die --oc-* Namen bleiben als Aliase,
// weil Inline-Styles in den render_*-Funktionen sie verwenden.
const THEME_CSS: &str = r#"
@font-face {
  font-family: 'Geist';
  font-style: normal;
  font-weight: 100 900;
  font-display: swap;
  src: url('/assets/fonts/geist-latin.woff2') format('woff2');
}
@font-face {
  font-family: 'Geist Mono';
  font-style: normal;
  font-weight: 100 900;
  font-display: swap;
  src: url('/assets/fonts/geist-mono-latin.woff2') format('woff2');
}

:root, [data-mode="light"] {
  color-scheme: light;
  --background: #F5F7FA;
  --surface: #FFFFFF;
  --surface-2: #F7F9FB;
  --foreground: #0F1B2D;
  --muted: #5F6B7E;
  --border: #E4E8EE;
  --border-strong: #D3D9E2;
  --border-subtle: #EEF1F5;
  --hover: rgb(15 27 45 / 0.05);
  --card-shadow: 0 1px 2px rgb(15 27 45 / 0.04), 0 1px 3px rgb(15 27 45 / 0.03);
  --pop-shadow: 0 10px 30px -8px rgb(15 27 45 / 0.22), 0 2px 6px rgb(15 27 45 / 0.06);

  --accent: #3EE6B0;
  --accent-fg: #062A1F;
  --accent-strong: #2CCB98;
  --accent-soft: #DDFBF0;
  --accent-text: #0A7A58;
  --accent-shadow: 0 1px 2px rgb(10 122 88 / 0.18), 0 4px 12px -4px rgb(44 203 152 / 0.45);
  --focus-ring: 0 0 0 3px rgb(62 230 176 / 0.35);

  --neg: #D93036;
  --neg-soft: #FDECEC;

  --side: #0B2545;
  --side-text: #FFFFFF;
  --side-muted: #A9B8CC;
  --side-border: #0B2545;
  --side-hover: rgb(255 255 255 / 0.06);
  --side-active: rgb(62 230 176 / 0.14);
  --side-active-text: #5EF0C2;
  --brand-wave: #8DA9C4;

  --backdrop: rgb(11 37 69 / 0.45);

  --oc-surface: var(--surface);
  --oc-surface-2: var(--surface-2);
  --oc-text: var(--foreground);
  --oc-muted: var(--muted);
  --oc-border: var(--border);
  --oc-danger: var(--neg);
  --oc-link: var(--accent-text);
  --oc-folder-stroke: #13315C;
  --oc-folder-fill: #DCE6F2;
  --oc-file-fill: #F5F7FA;
  --oc-file-corner: #E4E8EE;
  --oc-file-stroke: #5F6B7E;

  --font: 'Geist', system-ui, -apple-system, 'Segoe UI', sans-serif;
  --font-mono: 'Geist Mono', ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
}
[data-mode="dark"] {
  color-scheme: dark;
  --background: #0A1322;
  --surface: #0F1B2E;
  --surface-2: #13223A;
  --foreground: #E7EDF5;
  --muted: #8A9AB2;
  --border: #1C2A40;
  --border-strong: #2A3A54;
  --border-subtle: #16233A;
  --hover: rgb(255 255 255 / 0.06);
  --card-shadow: 0 1px 2px rgb(0 0 0 / 0.25);
  --pop-shadow: 0 12px 32px -8px rgb(0 0 0 / 0.6), 0 0 0 1px rgb(255 255 255 / 0.04);

  --accent: #3EE6B0;
  --accent-fg: #062A1F;
  --accent-strong: #3EE6B0;
  --accent-soft: rgb(62 230 176 / 0.14);
  --accent-text: #5EF0C2;
  --accent-shadow: 0 0 0 1px rgb(62 230 176 / 0.25), 0 6px 18px -8px rgb(62 230 176 / 0.6);

  --neg: #FF6B6B;
  --neg-soft: rgb(255 107 107 / 0.12);

  --side: #071020;
  --side-muted: #8A9AB2;
  --side-border: #152238;

  --backdrop: rgb(0 0 0 / 0.6);

  --oc-folder-stroke: #8DA9C4;
  --oc-folder-fill: rgb(141 169 196 / 0.18);
  --oc-file-fill: #13223A;
  --oc-file-corner: #2A3A54;
  --oc-file-stroke: #8A9AB2;
}

* { box-sizing: border-box; }
[hidden] { display: none !important; }
html { -webkit-font-smoothing: antialiased; -moz-osx-font-smoothing: grayscale; }
body {
  margin: 0;
  font-family: var(--font);
  font-size: 15px;
  background: var(--background);
  color: var(--foreground);
  min-height: 100vh;
}
a { color: var(--accent-text); text-decoration: none; }
a:hover { text-decoration: underline; }
h1, h2, h3 { letter-spacing: -0.015em; font-weight: 600; }
h1 { font-size: 1.6rem; }
h2 { font-size: 1.3rem; }
h3 { font-size: 1.05rem; }
code, pre, kbd { font-family: var(--font-mono); }
:focus-visible { outline: none; box-shadow: var(--focus-ring); border-radius: 8px; }

/* ---------- App-Gerüst: marineblaue Seitenleiste + Inhalt ---------- */
.app { min-height: 100vh; display: flex; }
.side {
  width: 240px;
  flex-shrink: 0;
  position: sticky;
  top: 0;
  height: 100vh;
  overflow-y: auto;
  background: var(--side);
  color: var(--side-text);
  border-right: 1px solid var(--side-border);
  padding: 1rem;
  display: flex;
  flex-direction: column;
  gap: .25rem;
  /* Icons in der Seitenleiste folgen der Textfarbe */
  --oc-folder-stroke: currentColor;
  --oc-folder-fill: transparent;
}
.side-head { display: flex; align-items: center; justify-content: space-between; gap: .5rem; }
.brand {
  display: inline-flex;
  align-items: center;
  gap: .65rem;
  padding: .5rem .75rem;
  margin-bottom: 1rem;
  color: var(--side-text);
  font-size: 1.125rem;
  letter-spacing: -0.02em;
}
.brand:hover { text-decoration: none; }
.brand svg { border-radius: 8px; flex-shrink: 0; }
.brand b { font-weight: 700; }
.brand .wave { color: var(--brand-wave); font-weight: 400; }
.side-toggle {
  display: none;
  border: none;
  background: transparent;
  color: var(--side-text);
  padding: .5rem;
  border-radius: 8px;
  cursor: pointer;
}
.side-toggle:hover { background: var(--side-hover); }
.side-body { display: flex; flex-direction: column; flex: 1; min-height: 0; gap: .25rem; }
.nav-list { display: flex; flex-direction: column; gap: .2rem; }
.nav-item {
  display: flex;
  align-items: center;
  gap: .65rem;
  padding: .5rem .75rem;
  border-radius: 8px;
  color: var(--side-muted);
  font-size: .875rem;
  white-space: nowrap;
  transition: background-color .15s, color .15s;
}
.nav-item svg { width: 16px; height: 16px; flex-shrink: 0; }
.nav-item:hover { background: var(--side-hover); color: var(--side-text); text-decoration: none; }
.nav-item.active { background: var(--side-active); color: var(--side-active-text); font-weight: 500; }
.side .icon-btn { color: var(--side-muted); }
.side .icon-btn:hover { background: var(--side-hover); border-color: transparent; color: var(--side-text); }
/* Sidebar of the Tasks and Notes apps */
.nav-label-row { display: flex; align-items: center; justify-content: space-between; padding-right: .35rem; }
.side .icon-btn.nav-add { width: 24px; height: 24px; padding: 0; border-radius: 6px; }
.nav-item .nav-text { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
.nav-empty { padding: .3rem .75rem .5rem; font-size: .8rem; color: var(--side-muted); opacity: .75; }
.tasks-badge {
  margin-left: auto; min-width: 20px; text-align: center;
  font-size: .72rem; font-weight: 600; padding: .05rem .4rem; border-radius: 999px;
  background: rgb(255 255 255 / 0.1); color: var(--side-text);
  font-variant-numeric: tabular-nums;
}
.nav-item.active .tasks-badge { background: var(--accent); color: var(--accent-fg); }
.tasks-badge.overdue { background: var(--neg); color: #fff; }
.tasks-dot { width: 9px; height: 9px; border-radius: 999px; display: inline-block; flex-shrink: 0; margin: 0 3px; }
.tasks-dot.lg { width: 12px; height: 12px; margin: 0; }
.nav-sep { border: 0; border-top: 1px solid rgb(255 255 255 / 0.1); margin: .4rem .75rem; }
.nav-label {
  padding: .5rem .75rem .25rem;
  font-size: .7rem;
  font-weight: 600;
  letter-spacing: .06em;
  text-transform: uppercase;
  color: var(--side-muted);
  opacity: .8;
}
.side-foot { margin-top: auto; padding-top: .75rem; display: flex; flex-direction: column; gap: .2rem; }
.side-foot form { margin: 0; }
.side-foot .nav-item { width: 100%; border: none; background: transparent; cursor: pointer; font: inherit; font-size: .875rem; }
.sidebar-footer { font-size: .75rem; color: var(--side-muted); padding: .25rem .75rem; }

.content { flex: 1; min-width: 0; display: flex; flex-direction: column; }
.top-bar {
  display: flex;
  align-items: center;
  gap: 1rem;
  padding: 1.25rem 2.5rem 0;
}
.search-pill {
  display: flex;
  align-items: center;
  gap: .5rem;
  flex: 1;
  max-width: 520px;
  background: var(--surface);
  border: 1px solid var(--border-strong);
  border-radius: 10px;
  padding: 0 .35rem 0 .75rem;
  transition: border-color .15s, box-shadow .15s;
}
.search-pill:focus-within { border-color: var(--accent-strong); box-shadow: var(--focus-ring); }
.search-pill svg { color: var(--muted); flex-shrink: 0; }
.search-pill input {
  border: none;
  background: transparent;
  color: var(--foreground);
  outline: none;
  flex: 1;
  min-width: 100px;
  font: inherit;
  font-size: .875rem;
  padding: .55rem 0;
  box-shadow: none;
}
.search-btn {
  border: none;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  padding: .35rem .6rem;
  border-radius: 7px;
  font: inherit;
  font-weight: 500;
  font-size: .8rem;
}
.search-btn:hover { background: var(--hover); color: var(--foreground); }
.top-actions { display: flex; align-items: center; gap: .5rem; margin-left: auto; }
.top-link {
  display: inline-flex;
  align-items: center;
  color: var(--muted);
  font-size: .85rem;
  font-weight: 500;
  padding: .45rem .6rem;
  border-radius: 8px;
  border: none;
  background: none;
  cursor: pointer;
}
.top-link:hover { background: var(--hover); color: var(--foreground); text-decoration: none; }
.avatar {
  width: 36px;
  height: 36px;
  border-radius: 9999px;
  background: var(--accent);
  color: var(--accent-fg);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font: inherit;
  font-weight: 600;
  font-size: .8rem;
  border: none;
  cursor: pointer;
  padding: 0;
  overflow: hidden;
  box-shadow: var(--accent-shadow);
}
.avatar img { width: 100%; height: 100%; object-fit: cover; }

.workspace-frame { flex: 1; display: flex; padding: 1.25rem 2.5rem 2.25rem; min-width: 0; }
.main-panel {
  flex: 1;
  min-width: 0;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 16px;
  box-shadow: var(--card-shadow);
  padding: 1.5rem 1.75rem;
}
.main-panel > h2:first-child, .main-panel > div > h2:first-child { margin-top: 0; }

/* ---------- Inhalt ---------- */
.breadcrumbs {
  font-size: 1.5rem;
  font-weight: 600;
  letter-spacing: -0.02em;
  color: var(--foreground);
  margin-bottom: 1rem;
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: .4rem;
}
.breadcrumbs a { color: var(--muted); }
.breadcrumbs a:hover { color: var(--foreground); text-decoration: none; }
.action-bar { display: flex; align-items: center; gap: .6rem; flex-wrap: wrap; margin-bottom: 1.1rem; }

.btn-primary, .btn-outline {
  display: inline-flex;
  align-items: center;
  gap: .4rem;
  padding: .5rem .95rem;
  border-radius: 8px;
  font: inherit;
  font-size: .875rem;
  font-weight: 500;
  cursor: pointer;
  transition: background-color .15s, border-color .15s, box-shadow .15s;
}
.btn-primary { border: 1px solid var(--accent); background: var(--accent); color: var(--accent-fg); box-shadow: var(--accent-shadow); }
.btn-primary:hover { background: var(--accent-strong); border-color: var(--accent-strong); text-decoration: none; }
.btn-outline { border: 1px solid var(--border-strong); background: var(--surface); color: var(--foreground); }
.btn-outline:hover { background: var(--hover); text-decoration: none; }
.btn-outline.active { background: var(--accent-soft); border-color: var(--accent-strong); color: var(--accent-text); }
.btn-danger {
  padding: .35rem .7rem;
  border-radius: 7px;
  border: 1px solid var(--neg);
  background: var(--surface);
  color: var(--neg);
  font: inherit;
  font-size: .8rem;
  cursor: pointer;
}
.btn-danger:hover { background: var(--neg-soft); }

.view-seg { display: inline-flex; border: 1px solid var(--border-strong); border-radius: 8px; overflow: hidden; background: var(--surface); }
.view-seg button {
  display: inline-flex; align-items: center; justify-content: center;
  padding: .45rem .6rem; border: none; background: transparent;
  color: var(--muted); cursor: pointer;
}
.view-seg button:hover { color: var(--foreground); background: var(--hover); }
.view-seg button.active { background: var(--accent-soft); color: var(--accent-text); }

.inline-panel {
  display: flex;
  gap: .6rem;
  flex-wrap: wrap;
  align-items: center;
  padding: .85rem 1rem;
  background: var(--surface-2);
  border: 1px solid var(--border);
  border-radius: 12px;
  margin-bottom: 1rem;
}
.drop-zone {
  border: 2px dashed var(--border-strong);
  border-radius: 12px;
  padding: 1rem 1.25rem;
  background: var(--surface-2);
  margin-bottom: 1rem;
  transition: border-color .15s, background-color .15s;
}
.drop-zone.dragover { border-color: var(--accent-strong); background: var(--accent-soft); }

.menu-wrap { position: relative; display: inline-block; }
.dropdown-menu {
  position: absolute;
  top: calc(100% + 6px);
  left: 0;
  min-width: 200px;
  max-width: calc(100vw - 1.5rem);
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 12px;
  box-shadow: var(--pop-shadow);
  padding: .35rem;
  display: none;
  flex-direction: column;
  gap: .1rem;
  z-index: 40;
}
.dropdown-menu.open { display: flex; }
.dropdown-menu.profile-menu, .dropdown-menu.ctx-menu { right: 0; left: auto; min-width: 200px; }
.dropdown-menu.app-menu {
  right: 0; left: auto; width: 280px; padding: .6rem;
  grid-template-columns: repeat(3, 1fr); gap: .35rem;
}
.dropdown-menu.app-menu.open { display: grid; }
.app-tile {
  display: flex; flex-direction: column; align-items: center; gap: .35rem;
  padding: .6rem .35rem; border-radius: 10px; text-decoration: none;
  color: var(--foreground); font-size: .78rem; font-weight: 500; text-align: center;
}
.app-tile:hover { background: var(--surface-2); text-decoration: none; }
.app-tile.active { background: var(--accent-soft, var(--surface-2)); color: var(--accent-text); font-weight: 600; }
.app-tile.active .app-tile-ic { background: var(--accent); color: var(--accent-fg); }
.app-tile-ic {
  width: 36px; height: 36px; border-radius: 10px;
  display: inline-flex; align-items: center; justify-content: center;
  background: var(--surface-2); border: 1px solid var(--border);
}
.app-tile.active .app-tile-ic { border-color: var(--accent); }
.app-tile-name {
  max-width: 100%; overflow: hidden; text-overflow: ellipsis;
  display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical;
}
.group-apps {
  margin-top: .65rem; padding-top: .65rem; border-top: 1px solid var(--border);
  display: flex; flex-direction: column; gap: .35rem;
}
.group-apps-title { font-size: .76rem; font-weight: 600; color: var(--muted); text-transform: uppercase; letter-spacing: .04em; }
.group-app-row {
  display: flex; align-items: center; justify-content: space-between; gap: .5rem;
  font-size: .85rem; padding: .2rem 0;
}
.group-app-label { display: inline-flex; align-items: center; gap: .4rem; min-width: 0; }
@media (display-mode: standalone) { .app-switcher { display: none; } }
.is-standalone .app-switcher { display: none; }
#app-switcher-btn[aria-expanded="true"] { background: var(--hover); color: var(--foreground); }
.menu-item {
  display: flex;
  align-items: center;
  gap: .6rem;
  padding: .5rem .7rem;
  border: none;
  background: transparent;
  color: var(--foreground);
  border-radius: 8px;
  font: inherit;
  font-size: .86rem;
  cursor: pointer;
  text-align: left;
  width: 100%;
  text-decoration: none;
}
.menu-item:hover { background: var(--hover); text-decoration: none; }
.menu-item.active { background: var(--accent-soft); color: var(--accent-text); font-weight: 500; }
.menu-item .sub-caret { margin-left: auto; color: var(--muted); display: inline-flex; }
.submenu-wrap { position: relative; }
.submenu {
  position: absolute;
  left: 100%;
  top: -.35rem;
  min-width: 290px;
  max-height: calc(100vh - 16px);
  overflow-y: auto;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 12px;
  box-shadow: var(--pop-shadow);
  padding: .35rem;
  display: none;
  flex-direction: column;
  gap: .1rem;
  z-index: 41;
}
.submenu-wrap:hover > .submenu, .submenu-wrap.open > .submenu { display: flex; }
.submenu-wrap:hover > .menu-item, .submenu-wrap.open > .menu-item { background: var(--hover); }
.menu-group-label {
  padding: .5rem .7rem .2rem;
  font-size: .68rem;
  font-weight: 600;
  letter-spacing: .06em;
  text-transform: uppercase;
  color: var(--muted);
}
.menu-group-label:first-child { padding-top: .3rem; }
.submenu .menu-item span:not(.menu-ext) { white-space: nowrap; }
.menu-item .menu-ext { margin-left: auto; padding-left: .75rem; color: var(--muted); font-family: var(--font-mono, ui-monospace, monospace); font-size: .78rem; }
@media (max-width: 720px) {
  .submenu { position: static; min-width: 0; max-height: none; border: none; box-shadow: none; padding: 0 0 .2rem .9rem; }
  .submenu-wrap:hover > .submenu { display: none; }
  .submenu-wrap.open > .submenu { display: flex; }
}

.modal-backdrop {
  position: fixed;
  inset: 0;
  background: var(--backdrop);
  display: none;
  align-items: center;
  justify-content: center;
  z-index: 60;
  padding: 1rem;
}
.modal-backdrop.open { display: flex; }
.modal-card {
  width: 100%;
  max-width: 460px;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 16px;
  padding: 1.4rem 1.5rem;
  box-shadow: var(--pop-shadow);
}
.modal-card h3 { margin-top: 0; }
.modal-actions { display: flex; justify-content: flex-end; gap: .6rem; margin-top: 1rem; }

input[type="text"], input[type="password"], input[type="email"], input[type="file"], input[type="search"], select, textarea, .oc-input {
  padding: .5rem .75rem;
  border-radius: 8px;
  border: 1px solid var(--border-strong);
  background: var(--surface);
  color: var(--foreground);
  font: inherit;
  font-size: .875rem;
  transition: border-color .15s, box-shadow .15s;
}
input[type="text"]:focus, input[type="password"]:focus, input[type="email"]:focus, input[type="search"]:focus, select:focus, textarea:focus, .oc-input:focus {
  outline: none;
  border-color: var(--accent-strong);
  box-shadow: var(--focus-ring);
}
input[type="checkbox"] { accent-color: var(--accent-strong); }

table { width: 100%; border-collapse: collapse; }
th {
  text-align: left;
  font-size: .72rem;
  font-weight: 500;
  letter-spacing: .05em;
  text-transform: uppercase;
  color: var(--muted);
  padding: .6rem .75rem;
  border-bottom: 1px solid var(--border);
}
th.sortable { cursor: pointer; user-select: none; }
th.sortable:hover { color: var(--foreground); }
td {
  padding: .65rem .75rem;
  border-bottom: 1px solid var(--border-subtle);
  vertical-align: middle;
  font-size: .875rem;
}
tbody tr:last-child td { border-bottom: none; }
tr:hover td { background: var(--hover); }
.name-cell { display: flex; align-items: center; gap: .6rem; }
.name-cell a, .grid-title a { color: var(--foreground); font-weight: 500; }
.name-cell a:hover, .grid-title a:hover { color: var(--accent-text); text-decoration: none; }
.thumb-sm { width: 28px; height: 28px; object-fit: cover; border-radius: 6px; flex-shrink: 0; }
.row-actions { display: flex; align-items: center; gap: .15rem; flex-wrap: nowrap; }
.nowrap { white-space: nowrap; }
.chip-action {
  display: inline-flex;
  align-items: center;
  padding: .28rem .65rem;
  border-radius: 7px;
  border: 1px solid var(--border-strong);
  background: var(--surface);
  color: var(--foreground);
  font-size: .8rem;
}
.chip-action:hover { background: var(--hover); text-decoration: none; }
.icon-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border-radius: 7px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--muted);
  cursor: pointer;
  padding: 0;
}
.icon-btn:hover { background: var(--hover); color: var(--foreground); text-decoration: none; }
.icon-btn.danger:hover { background: var(--neg-soft); color: var(--neg); }

.grid-view { display: grid; grid-template-columns: repeat(auto-fill, minmax(180px, 1fr)); gap: 1rem; }
.grid-card {
  border: 1px solid var(--border);
  border-radius: 12px;
  background: var(--surface);
  box-shadow: var(--card-shadow);
  display: flex;
  flex-direction: column;
  transition: border-color .15s, box-shadow .15s;
}
.grid-card:hover { border-color: var(--border-strong); box-shadow: var(--pop-shadow); }
.grid-preview {
  height: 120px;
  background: var(--surface-2);
  border-bottom: 1px solid var(--border);
  border-radius: 12px 12px 0 0;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
}
.grid-preview img { width: 100%; height: 100%; object-fit: cover; }
.grid-body { padding: .65rem .8rem; display: flex; flex-direction: column; gap: .35rem; }
.grid-title { font-size: .875rem; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.grid-meta { display: flex; align-items: center; justify-content: space-between; font-size: .75rem; color: var(--muted); }

.table-footer { text-align: center; color: var(--muted); font-size: .8rem; padding: 1.1rem 0 .25rem; }

.details-panel {
  width: 300px;
  background: var(--surface-2);
  border: 1px solid var(--border);
  border-radius: 14px;
  padding: 1.1rem 1.2rem;
  display: none;
  flex-direction: column;
  gap: .9rem;
  flex-shrink: 0;
}
.details-panel.open { display: flex; }
.details-head { display: flex; align-items: center; justify-content: space-between; font-weight: 600; font-size: 1rem; }
.details-preview {
  height: 150px;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 10px;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
}
.details-preview img { max-width: 100%; max-height: 100%; object-fit: contain; }
.meta-grid { display: grid; grid-template-columns: 110px 1fr; gap: .5rem .65rem; font-size: .82rem; }
.meta-k { color: var(--muted); }
.meta-v { color: var(--foreground); word-break: break-all; font-weight: 500; }

.editor-wrap { position: relative; border: 1px solid var(--border); border-radius: 12px; background: var(--surface); overflow: hidden; }
.editor-textarea {
  width: 100%; min-height: 62vh; padding: 1rem; border: none; outline: none; resize: vertical;
  font-family: var(--font-mono);
  font-size: .9rem; line-height: 1.6; background: transparent; color: var(--foreground); box-shadow: none;
}
.md-syntax-box { position: relative; min-height: 62vh; background: var(--surface); }
.md-syntax-hl, .md-syntax-ta {
  margin: 0; padding: 1rem;
  font-family: var(--font-mono);
  font-size: .9rem; line-height: 1.6; white-space: pre-wrap; word-wrap: break-word; tab-size: 2;
}
.md-syntax-hl { position: absolute; inset: 0; pointer-events: none; color: var(--foreground); overflow: auto; }
.md-syntax-ta {
  position: relative; width: 100%; min-height: 62vh; border: none; outline: none; resize: vertical;
  background: transparent; color: transparent; caret-color: var(--foreground); box-shadow: none;
}
.hl-h { color: #3B6FD8; font-weight: 700; }
.hl-b { color: #D9480F; font-weight: 700; }
.hl-i { color: #0CA678; font-style: italic; }
.hl-c { color: #AE3EC9; background: rgba(174,62,201,.08); border-radius: 3px; }
.hl-l { color: #1971C2; text-decoration: underline; }
[data-mode="dark"] .hl-h { color: #6E9BF5; }
[data-mode="dark"] .hl-b { color: #F28A55; }
[data-mode="dark"] .hl-i { color: #3EE6B0; }
[data-mode="dark"] .hl-c { color: #D09CF0; background: rgba(208,156,240,.12); }
[data-mode="dark"] .hl-l { color: #74C0FC; }
.wysiwyg-bar { display: flex; gap: .4rem; flex-wrap: wrap; padding: .5rem .75rem; border-bottom: 1px solid var(--border); background: var(--surface-2); }
.wysiwyg-area { min-height: 58vh; padding: 1rem 1.25rem; outline: none; line-height: 1.6; }

.muted { color: var(--muted); }
.err { color: var(--neg); font-weight: 500; }
iframe { width: 100%; height: 78vh; border: 1px solid var(--border); border-radius: 12px; background: #fff; }

/* ---------- Anmeldung (ohne Seitenleiste) ---------- */
.auth-wrap { min-height: 100vh; display: flex; flex-direction: column; align-items: center; justify-content: center; padding: 2rem 1rem; gap: 1.5rem; }
.auth-brand { display: inline-flex; align-items: center; gap: .7rem; color: var(--foreground); font-size: 1.4rem; letter-spacing: -0.02em; }
.auth-brand:hover { text-decoration: none; }
.auth-brand svg { border-radius: 10px; width: 40px; height: 40px; }
.auth-brand b { font-weight: 700; }
.auth-brand .wave { color: var(--muted); font-weight: 400; }
.login-card {
  width: 100%;
  max-width: 400px;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 16px;
  padding: 1.75rem;
  box-shadow: var(--card-shadow);
}
.login-card h1 { font-size: 1.35rem; margin: 0 0 .35rem; }
.auth-langs { display: flex; gap: .25rem; }

/* ---------- Profil & Einstellungen ---------- */
.page-wrap { max-width: 920px; }
.page-head { margin-bottom: 1.5rem; }
.page-head h1 { font-size: 1.5rem; margin: 0 0 .25rem; }
.page-head p { margin: 0; font-size: .9rem; }
.alert {
  display: flex; align-items: center; gap: .6rem;
  padding: .7rem .9rem; margin-bottom: 1.25rem;
  border-radius: 10px; border: 1px solid; font-size: .875rem; font-weight: 500;
}
.alert svg { flex-shrink: 0; }
.alert .icon-btn { margin-left: auto; color: inherit; }
.alert-ok { background: var(--accent-soft); border-color: color-mix(in srgb, var(--accent-strong) 45%, transparent); color: var(--accent-text); }
.alert-err { background: var(--neg-soft); border-color: color-mix(in srgb, var(--neg) 40%, transparent); color: var(--neg); }
.badge {
  display: inline-flex; align-items: center;
  padding: .12rem .5rem; border-radius: 6px;
  font-size: .72rem; font-weight: 600; letter-spacing: .02em;
  background: var(--surface-2); color: var(--muted); border: 1px solid var(--border);
}
.badge-accent { background: var(--accent-soft); color: var(--accent-text); border-color: transparent; }

.profile-hero {
  display: flex; align-items: center; gap: 1.25rem; flex-wrap: wrap;
  padding: 1.25rem; margin-bottom: 1rem;
  border: 1px solid var(--border); border-radius: 14px; background: var(--surface-2);
}
.avatar-xl {
  position: relative; width: 88px; height: 88px; border-radius: 9999px; flex-shrink: 0;
  display: inline-flex; align-items: center; justify-content: center;
  background: var(--accent); color: var(--accent-fg); font-size: 1.75rem; font-weight: 600;
  box-shadow: var(--accent-shadow); cursor: pointer;
}
.avatar-xl img { width: 100%; height: 100%; border-radius: 9999px; object-fit: cover; }
.avatar-cam {
  position: absolute; right: -2px; bottom: -2px; width: 30px; height: 30px; border-radius: 9999px;
  display: inline-flex; align-items: center; justify-content: center;
  background: var(--surface); color: var(--foreground); border: 1px solid var(--border-strong);
  box-shadow: var(--card-shadow); transition: background-color .15s;
}
.avatar-xl:hover .avatar-cam { background: var(--accent-soft); color: var(--accent-text); }
.avatar-xl:focus-within { box-shadow: var(--focus-ring); }
.hero-text { display: flex; flex-direction: column; gap: .2rem; min-width: 0; }
.hero-name { font-size: 1.2rem; font-weight: 600; letter-spacing: -0.01em; }
.hero-meta { display: flex; align-items: center; gap: .5rem; flex-wrap: wrap; font-size: .875rem; }
.hero-actions { margin-left: auto; display: flex; flex-direction: column; align-items: flex-end; gap: .4rem; }
.hero-actions .row { display: flex; gap: .5rem; flex-wrap: wrap; justify-content: flex-end; }
.hero-actions form { margin: 0; }
.hint { font-size: .78rem; color: var(--muted); }

.set-card {
  display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.6fr); gap: 1.5rem;
  padding: 1.25rem 0; border-top: 1px solid var(--border);
}
.set-card:first-of-type { border-top: none; }
.set-info h2 { font-size: 1rem; margin: 0 0 .3rem; }
.set-info p { margin: 0; font-size: .85rem; color: var(--muted); line-height: 1.5; }
.set-body { display: flex; flex-direction: column; gap: .9rem; min-width: 0; }
.set-body form { display: flex; flex-direction: column; gap: .9rem; margin: 0; }
.field { display: flex; flex-direction: column; gap: .35rem; }
.field > label, .field-label { font-size: .8rem; font-weight: 500; color: var(--foreground); }
.field input { width: 100%; }
.field input[readonly] { background: var(--surface-2); color: var(--muted); }
.form-actions { display: flex; justify-content: flex-end; gap: .5rem; }
.pw-field { position: relative; display: flex; }
.pw-field input { padding-right: 2.5rem; }
.pw-field .icon-btn { position: absolute; right: .3rem; top: 50%; transform: translateY(-50%); }

.choice-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); gap: .75rem; }
.choice-grid.two { grid-template-columns: repeat(2, minmax(0, 1fr)); }
.choice-grid.three { grid-template-columns: repeat(3, minmax(0, 1fr)); }
.choice {
  display: flex; flex-direction: column; gap: .55rem; padding: .6rem;
  border: 1px solid var(--border-strong); border-radius: 12px; background: var(--surface);
  color: var(--foreground); font: inherit; font-size: .85rem; font-weight: 500; text-align: left;
  cursor: pointer; transition: border-color .15s, box-shadow .15s, background-color .15s;
}
.choice:hover { border-color: var(--muted); }
.choice.active { border-color: var(--accent-strong); box-shadow: 0 0 0 1px var(--accent-strong); background: var(--accent-soft); }
.choice-label { display: flex; align-items: center; gap: .45rem; padding: 0 .15rem; }
.choice-check { margin-left: auto; color: var(--accent-text); visibility: hidden; }
.choice.active .choice-check { visibility: visible; }
.choice.inline { flex-direction: row; align-items: center; padding: .7rem .8rem; }
.choice.inline .choice-label { padding: 0; flex: 1; }
.lang-code {
  display: inline-flex; align-items: center; justify-content: center; width: 30px; height: 22px;
  border-radius: 5px; background: var(--surface-2); border: 1px solid var(--border);
  font-size: .7rem; font-weight: 700; letter-spacing: .04em; color: var(--muted);
}
/* Mini-Vorschau des Erscheinungsbilds */
.theme-prev { height: 68px; border-radius: 8px; overflow: hidden; display: flex; border: 1px solid var(--border); }
.theme-prev .tp-side { width: 26%; }
.theme-prev .tp-main { flex: 1; padding: 8px; display: flex; flex-direction: column; gap: 5px; }
.theme-prev .tp-bar { height: 6px; border-radius: 3px; }
.theme-prev .tp-btn { width: 34%; height: 8px; border-radius: 3px; background: #3EE6B0; }
.tp-light .tp-side { background: #0B2545; }
.tp-light .tp-main { background: #F5F7FA; }
.tp-light .tp-bar { background: #D3D9E2; }
.tp-dark .tp-side { background: #071020; }
.tp-dark .tp-main { background: #0F1B2E; }
.tp-dark .tp-bar { background: #2A3A54; }
.tp-auto { position: relative; }
.tp-auto .tp-half { display: flex; flex: 1; }
.tp-auto .tp-half + .tp-half { position: absolute; inset: 0; clip-path: polygon(100% 0, 100% 100%, 0 100%); }

.copy-field { display: flex; gap: .4rem; }
.copy-field input { flex: 1; min-width: 0; font-family: var(--font-mono); font-size: .8rem; background: var(--surface-2); }
.kv { display: grid; grid-template-columns: max-content 1fr; gap: .4rem 1rem; font-size: .875rem; margin: 0; }
.kv dt { color: var(--muted); }
.kv dd { margin: 0; font-weight: 500; }

/* ---------- Mobil: Seitenleiste wird zur Kopfzeile mit Menü ---------- */
@media (max-width: 860px) {
  .app { flex-direction: column; }
  .side { width: auto; height: auto; position: sticky; top: 0; z-index: 50; padding: .5rem .75rem; border-right: none; border-bottom: 1px solid var(--side-border); }
  .brand { margin-bottom: 0; }
  .side-toggle { display: inline-flex; }
  .side-body { display: none; padding-bottom: .5rem; }
  .side.open .side-body { display: flex; }
  .top-bar { padding: 1rem 1rem 0; }
  .workspace-frame { padding: 1rem 1rem 1.5rem; }
  .main-panel { padding: 1.1rem 1rem; border-radius: 14px; }
  .details-panel.open { position: fixed; inset: auto .75rem .75rem .75rem; width: auto; max-height: 70vh; overflow-y: auto; z-index: 55; box-shadow: var(--pop-shadow); background: var(--surface); }
  .top-bar { gap: .5rem; }
  .search-pill { min-width: 0; }
  .search-pill input { min-width: 0; }
  #file-table th:nth-child(4), #file-table td:nth-child(4) { display: none; }
  .set-card { grid-template-columns: 1fr; gap: .9rem; }
  .hero-actions { margin-left: 0; align-items: flex-start; width: 100%; }
  .hero-actions .row { justify-content: flex-start; }
}
@media (max-width: 560px) {
  .search-btn { display: none; }
  #file-table th:nth-child(3), #file-table td:nth-child(3) { display: none; }
  .breadcrumbs { font-size: 1.25rem; }
}

/* ---------- Verwaltung ---------- */
.admin-page { max-width: 1080px; }
.admin-page [hidden] { display: none !important; }
.stat-grid { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: .75rem; margin-bottom: 1.5rem; }
.stat-card {
  display: flex; flex-direction: column; gap: .15rem; padding: .9rem 1rem;
  border: 1px solid var(--border); border-radius: 14px; background: var(--surface-2);
}
.stat-head { display: flex; align-items: center; justify-content: space-between; font-size: .78rem; font-weight: 500; color: var(--muted); }
.stat-head svg { color: var(--accent-text); }
.stat-value { font-size: 1.45rem; font-weight: 600; letter-spacing: -0.01em; font-variant-numeric: tabular-nums; }
.stat-sub { font-size: .75rem; color: var(--muted); }
.tabs { display: flex; gap: .25rem; border-bottom: 1px solid var(--border); margin-bottom: 1rem; overflow-x: auto; }
.tab {
  display: inline-flex; align-items: center; gap: .45rem; padding: .6rem .85rem; margin-bottom: -1px;
  border-bottom: 2px solid transparent; color: var(--muted); font-size: .875rem; font-weight: 500; white-space: nowrap;
}
.tab:hover { color: var(--foreground); text-decoration: none; }
.tab.active { color: var(--foreground); border-bottom-color: var(--accent-strong); }
.tab .count {
  font-size: .7rem; font-weight: 600; padding: .05rem .45rem; border-radius: 9999px;
  background: var(--surface-2); border: 1px solid var(--border); color: var(--muted);
}
.tab.active .count { background: var(--accent-soft); color: var(--accent-text); border-color: transparent; }
.admin-toolbar { display: flex; gap: .6rem; align-items: center; flex-wrap: wrap; margin-bottom: .9rem; }
.search-input { position: relative; display: flex; flex: 1; min-width: 200px; }
.search-input svg { position: absolute; left: .7rem; top: 50%; transform: translateY(-50%); color: var(--muted); pointer-events: none; }
.search-input input { width: 100%; padding-left: 2.1rem; }
.admin-toolbar .btn-primary { margin-left: auto; }
.user-list { border: 1px solid var(--border); border-radius: 14px; background: var(--surface); }
.user-row {
  display: grid; grid-template-columns: minmax(0, 2.4fr) minmax(0, 1.5fr) minmax(0, 1fr) minmax(0, .8fr) 36px;
  align-items: center; gap: 1rem; padding: .75rem 1rem; border-top: 1px solid var(--border);
}
.user-row:first-child { border-top: none; }
.user-row.head {
  padding: .55rem 1rem; background: var(--surface-2); border-radius: 14px 14px 0 0;
  font-size: .7rem; font-weight: 600; letter-spacing: .06em; text-transform: uppercase; color: var(--muted);
}
.user-row.is-off .user-ident .avatar { filter: grayscale(1); opacity: .55; }
.user-row.is-off .user-name { color: var(--muted); }
.user-ident { display: flex; align-items: center; gap: .75rem; min-width: 0; }
.user-ident .avatar, .chip .avatar, .picker-item .avatar { cursor: default; flex-shrink: 0; box-shadow: none; }
.user-text { display: flex; flex-direction: column; gap: .1rem; min-width: 0; }
.user-name { display: flex; align-items: center; gap: .4rem; font-size: .9rem; font-weight: 600; min-width: 0; }
.user-name .nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.user-sub { font-size: .78rem; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.badges { display: flex; align-items: center; gap: .45rem; flex-wrap: wrap; }
.status-dot { display: inline-flex; align-items: center; gap: .35rem; font-size: .8rem; color: var(--muted); }
.status-dot::before { content: ""; width: 7px; height: 7px; border-radius: 50%; background: var(--border-strong); }
.status-dot.on { color: var(--foreground); }
.status-dot.on::before { background: var(--accent-strong); box-shadow: 0 0 0 3px var(--accent-soft); }
.cell-muted { font-size: .82rem; color: var(--muted); font-variant-numeric: tabular-nums; }
.cell-label { display: none; }
.c-menu { justify-self: end; }
.dropdown-menu form { margin: 0; display: flex; }
.menu-item.danger { color: var(--neg); }
.menu-item.danger:hover { background: var(--neg-soft); }
.menu-item:disabled { opacity: .45; cursor: not-allowed; }
.menu-item:disabled:hover { background: transparent; }
.menu-sep { height: 1px; background: var(--border); margin: .25rem .2rem; }
.menu-note { display: flex; gap: .45rem; align-items: flex-start; padding: .45rem .7rem .3rem; font-size: .75rem; line-height: 1.4; color: var(--muted); max-width: 260px; }
.menu-note svg { flex-shrink: 0; margin-top: 1px; }
.list-empty { padding: 1.5rem 1rem; text-align: center; font-size: .875rem; color: var(--muted); }
.empty-state {
  display: flex; flex-direction: column; align-items: center; text-align: center; gap: .35rem;
  padding: 2.5rem 1rem; border: 1px dashed var(--border-strong); border-radius: 14px; color: var(--muted);
}
.empty-state h3 { margin: .35rem 0 0; font-size: 1rem; color: var(--foreground); }
.empty-state p { margin: 0 0 .75rem; max-width: 400px; font-size: .85rem; line-height: 1.5; }
.icon-tile {
  width: 40px; height: 40px; border-radius: 11px; flex-shrink: 0;
  display: inline-flex; align-items: center; justify-content: center;
  background: var(--accent-soft); color: var(--accent-text);
}
.card-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(300px, 1fr)); gap: .9rem; }
.admin-card {
  display: flex; flex-direction: column; gap: .85rem; padding: 1rem;
  border: 1px solid var(--border); border-radius: 14px; background: var(--surface);
}
.admin-card-head { display: flex; align-items: center; gap: .75rem; min-width: 0; }
.admin-card-head .user-text { flex: 1; }
.admin-card-head .title { font-size: .95rem; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.chips { display: flex; flex-wrap: wrap; gap: .4rem; }
.chip {
  display: inline-flex; align-items: center; gap: .4rem; max-width: 100%;
  padding: .2rem .55rem .2rem .25rem; border: 1px solid var(--border); border-radius: 9999px;
  background: var(--surface-2); font-size: .8rem;
}
.chip.has-x { padding-right: .2rem; }
.chip .avatar { width: 22px; height: 22px; font-size: .58rem; }
.chip .chip-ic { display: inline-flex; width: 22px; height: 22px; align-items: center; justify-content: center; border-radius: 9999px; background: var(--surface); color: var(--muted); }
.chip .chip-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.chip .perm { font-size: .7rem; color: var(--muted); }
.chip form { margin: 0; display: inline-flex; }
.chip-x {
  width: 20px; height: 20px; padding: 0; border: none; border-radius: 9999px; background: none;
  display: inline-flex; align-items: center; justify-content: center;
  color: var(--muted); font-size: 1rem; line-height: 1; cursor: pointer;
}
.chip-x:hover { background: var(--neg-soft); color: var(--neg); }
.card-foot {
  display: flex; align-items: center; justify-content: space-between; gap: .5rem; flex-wrap: wrap;
  margin-top: auto; padding-top: .75rem; border-top: 1px solid var(--border); font-size: .8rem; color: var(--muted);
}
.btn-sm { padding: .35rem .7rem; font-size: .8rem; }
.modal-card.wide { max-width: 540px; }
.modal-card form { display: flex; flex-direction: column; gap: .9rem; margin: 0; }
.modal-card .modal-desc { margin: -.35rem 0 .9rem; font-size: .875rem; line-height: 1.5; color: var(--muted); }
.modal-card .modal-actions { margin-top: .25rem; }
.modal-card { max-height: calc(100vh - 2rem); overflow-y: auto; }
.field-row { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: .75rem; }
.field-label .opt { font-weight: 400; color: var(--muted); }
.pw-row { display: flex; gap: .5rem; }
.pw-row .pw-field { flex: 1; }
.pw-row .pw-field input { width: 100%; }
.sr-only { position: absolute; width: 1px; height: 1px; padding: 0; margin: -1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; border: 0; }
.choice:has(input:checked) { border-color: var(--accent-strong); box-shadow: 0 0 0 1px var(--accent-strong); background: var(--accent-soft); }
.choice:has(input:checked) .choice-check { visibility: visible; }
.choice:has(input:focus-visible) { box-shadow: var(--focus-ring); }
.choice:has(input:disabled) { opacity: .55; cursor: not-allowed; }
.choice-text { display: flex; flex-direction: column; gap: .1rem; flex: 1; min-width: 0; }
.choice-text .hint { font-weight: 400; }
.choice-ic { color: var(--muted); display: inline-flex; }
.switch-row {
  display: flex; align-items: center; justify-content: space-between; gap: 1rem;
  padding: .7rem .8rem; border: 1px solid var(--border-strong); border-radius: 12px; cursor: pointer;
}
.switch-row .choice-text { gap: .15rem; }
.switch {
  appearance: none; -webkit-appearance: none; position: relative; flex-shrink: 0; margin: 0;
  width: 38px; height: 22px; border-radius: 9999px; background: var(--border-strong); cursor: pointer; transition: background-color .15s;
}
.switch::after {
  content: ""; position: absolute; top: 3px; left: 3px; width: 16px; height: 16px; border-radius: 50%;
  background: #fff; box-shadow: 0 1px 2px rgba(0,0,0,.25); transition: transform .15s;
}
.switch:checked { background: var(--accent-strong); }
.switch:checked::after { transform: translateX(16px); }
.switch:focus-visible { outline: none; box-shadow: var(--focus-ring); }
.switch:disabled { opacity: .5; cursor: not-allowed; }
.locked-note {
  display: flex; gap: .5rem; align-items: flex-start; padding: .6rem .75rem;
  border: 1px solid var(--border); border-radius: 10px; background: var(--surface-2);
  font-size: .8rem; line-height: 1.45; color: var(--muted);
}
.locked-note svg { flex-shrink: 0; margin-top: 1px; }
.picker-list { display: flex; flex-direction: column; gap: .1rem; max-height: 300px; overflow-y: auto; margin: .6rem 0 0; }
.picker-item {
  display: flex; align-items: center; gap: .65rem; width: 100%; padding: .45rem .55rem;
  border: none; border-radius: 10px; background: transparent; color: var(--foreground);
  font: inherit; text-align: left; cursor: pointer;
}
.picker-item:hover, .picker-item:focus-visible { background: var(--hover); outline: none; }
.picker-item .avatar { width: 30px; height: 30px; font-size: .68rem; }
.picker-item .picker-add { margin-left: auto; color: var(--accent-text); display: inline-flex; }
@media (max-width: 900px) {
  .stat-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
}
@media (max-width: 720px) {
  .user-row.head { display: none; }
  .user-row { display: flex; flex-wrap: wrap; gap: .45rem .9rem; }
  .user-row .c-ident { flex: 1 1 calc(100% - 52px); order: 0; }
  .user-row .c-menu { order: 1; }
  .user-row .c-role { order: 2; flex-basis: 100%; padding-left: calc(36px + .75rem); }
  .user-row .c-seen, .user-row .c-store { order: 3; padding-left: calc(36px + .75rem); }
  .user-row .c-store { padding-left: 0; }
  .cell-label { display: inline; margin-right: .3rem; }
  .field-row { grid-template-columns: 1fr; }
  .admin-toolbar .btn-primary { margin-left: 0; }
  .card-grid { grid-template-columns: 1fr; }
}
"#;

pub const LOGO_SVG: &str = include_str!("../assets/brand/mokka-mark.svg");
pub const FAVICON_SVG: &str = include_str!("../assets/brand/mokka-mark-small.svg");

pub const FOLDER_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="24" height="24" style="flex-shrink:0" aria-hidden="true">
  <path d="M3 6a2 2 0 0 1 2-2h4.6l2 2H19a2 2 0 0 1 2 2v1H3V6z" fill="var(--oc-folder-stroke)"/>
  <rect x="2" y="8" width="20" height="12" rx="2.5" fill="var(--oc-folder-fill)" stroke="var(--oc-folder-stroke)" stroke-width="1.2"/>
</svg>"##;

const FILE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="22" height="22" style="flex-shrink:0" aria-hidden="true">
  <path d="M6 2h8l5 5v13a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z" fill="var(--oc-file-fill)" stroke="var(--oc-file-stroke)" stroke-width="1.3"/>
  <path d="M14 2v5h5" fill="var(--oc-file-corner)" stroke="var(--oc-file-stroke)" stroke-width="1.3"/>
</svg>"##;

const SHARE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><line x1="19" y1="8" x2="19" y2="14"/><line x1="16" y1="11" x2="22" y2="11"/></svg>"##;
const EDIT_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4Z"/></svg>"##;
const DOWNLOAD_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/><polyline points="7 10 12 15 17 10"/><line x1="12" y1="15" x2="12" y2="3"/></svg>"##;
const DELETE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="3 6 5 6 21 6"/><path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6"/><path d="M10 11v6"/><path d="M14 11v6"/><path d="M9 6V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2"/></svg>"##;
const INFO_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="10"/><line x1="12" y1="16" x2="12" y2="12"/><line x1="12" y1="8" x2="12.01" y2="8"/></svg>"##;
const MOVE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12h14"/><path d="m12 5 7 7-7 7"/></svg>"##;
const COPY_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="9" y="9" width="13" height="13" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/></svg>"##;
const NAV_FOLDER_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>"##;
const SEARCH_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/></svg>"##;
const LOGOUT_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" y1="12" x2="9" y2="12"/></svg>"##;
const MENU_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="22" height="22" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><line x1="4" y1="6" x2="20" y2="6"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="18" x2="20" y2="18"/></svg>"##;
const ADMIN_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 13c0 5-3.5 7.5-7.66 8.95a1 1 0 0 1-.67-.01C7.5 20.5 4 18 4 13V6a1 1 0 0 1 1-1c2 0 4.5-1.2 6.24-2.72a1.17 1.17 0 0 1 1.52 0C14.51 3.81 17 5 19 5a1 1 0 0 1 1 1z"/></svg>"##;
const SETTINGS_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z"/><circle cx="12" cy="12" r="3"/></svg>"##;
const USER_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="8" r="4"/><path d="M4 21a8 8 0 0 1 16 0"/></svg>"##;
const CAMERA_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14.5 4h-5L7 7H4a2 2 0 0 0-2 2v9a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2V9a2 2 0 0 0-2-2h-3l-2.5-3z"/><circle cx="12" cy="13" r="3"/></svg>"##;
const CHECK_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="20 6 9 17 4 12"/></svg>"##;
const CHECK_CIRCLE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="10"/><path d="m9 12 2 2 4-4"/></svg>"##;
const ALERT_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="10"/><line x1="12" y1="8" x2="12" y2="12"/><line x1="12" y1="16" x2="12.01" y2="16"/></svg>"##;
const SUN_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.93 4.93l1.41 1.41M17.66 17.66l1.41 1.41M2 12h2M20 12h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/></svg>"##;
const MOON_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3a6 6 0 0 0 9 9 9 9 0 1 1-9-9Z"/></svg>"##;
const MONITOR_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="3" width="20" height="14" rx="2"/><line x1="8" y1="21" x2="16" y2="21"/><line x1="12" y1="17" x2="12" y2="21"/></svg>"##;
const SIDEBAR_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="2"/><line x1="15" y1="3" x2="15" y2="21"/></svg>"##;

const APP_GRID_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><rect x="14" y="14" width="7" height="7" rx="1.5"/></svg>"##;

const GLOBE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="10"/><line x1="2" y1="12" x2="22" y2="12"/><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>"##;

fn app_icon_svg(icon: &str) -> String {
    match icon {
        "folder" => NAV_FOLDER_ICON_SVG.to_string(),
        "code" => CODE_ICON_SVG.to_string(),
        "tasks" | "notes" => icons::icon(icon),
        _ => GLOBE_ICON_SVG.to_string(),
    }
}

fn is_safe_http_url(url: &str) -> bool {
    let t = url.trim();
    (t.starts_with("http://") || t.starts_with("https://")) && !t.chars().any(|c| c.is_control())
}
const CODE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>"##;
const WYSIWYG_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>"##;
const PLUS_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 5v14"/><path d="M5 12h14"/></svg>"##;
const USERS_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87"/><path d="M16 3.13a4 4 0 0 1 0 7.75"/></svg>"##;
const KEY_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="7.5" cy="15.5" r="5.5"/><path d="m21 2-9.6 9.6"/><path d="m15.5 7.5 3 3L22 7l-3-3"/></svg>"##;
const POWER_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 2v10"/><path d="M18.4 6.6a9 9 0 1 1-12.77.04"/></svg>"##;
const LOCK_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>"##;
const LAYERS_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m12 2 10 5-10 5L2 7z"/><path d="m2 17 10 5 10-5"/><path d="m2 12 10 5 10-5"/></svg>"##;
const DRIVE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M22 12H2"/><path d="M5.45 5.11 2 12v6a2 2 0 0 0 2 2h16a2 2 0 0 0 2-2v-6l-3.45-6.89A2 2 0 0 0 16.76 4H7.24a2 2 0 0 0-1.79 1.11z"/><line x1="6" y1="16" x2="6.01" y2="16"/><line x1="10" y1="16" x2="10.01" y2="16"/></svg>"##;
const SPARK_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M5.6 18.4l2.1-2.1M16.3 7.7l2.1-2.1"/></svg>"##;
const MORE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="currentColor" aria-hidden="true"><circle cx="12" cy="5" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="12" cy="19" r="1.8"/></svg>"##;
const LIST_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><line x1="8" y1="6" x2="21" y2="6"/><line x1="8" y1="12" x2="21" y2="12"/><line x1="8" y1="18" x2="21" y2="18"/><line x1="3" y1="6" x2="3.01" y2="6"/><line x1="3" y1="12" x2="3.01" y2="12"/><line x1="3" y1="18" x2="3.01" y2="18"/></svg>"##;
const OFFICE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><polyline points="14 3 14 8 19 8"/><line x1="9" y1="13" x2="15" y2="13"/><line x1="9" y1="17" x2="13" y2="17"/></svg>"##;
const DOC_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><polyline points="14 3 14 8 19 8"/><line x1="9" y1="12" x2="15" y2="12"/><line x1="9" y1="15.5" x2="15" y2="15.5"/><line x1="9" y1="19" x2="12" y2="19"/></svg>"##;
const SHEET_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="16" rx="2"/><line x1="3" y1="10" x2="21" y2="10"/><line x1="3" y1="15" x2="21" y2="15"/><line x1="9" y1="4" x2="9" y2="20"/></svg>"##;
const SLIDES_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="4" width="18" height="12" rx="2"/><line x1="12" y1="16" x2="12" y2="20"/><line x1="8" y1="20" x2="16" y2="20"/></svg>"##;
const DRAW_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="8" cy="8" r="4"/><rect x="12" y="12" width="9" height="9" rx="1.5"/><path d="M4 21l4-7 4 7z"/></svg>"##;
const CHEVRON_RIGHT_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="9 6 15 12 9 18"/></svg>"##;

/// Office formats offered under "New → Office document", grouped by kind.
/// Every extension must be known to `wopi::office_mime_type` so the file
/// opens in Collabora.
const OFFICE_FORMATS: &[(OfficeGroup, &[(&str, &str)])] = &[
    (OfficeGroup::Text, &[
        ("odt", "OpenDocument Text"),
        ("docx", "Word"),
        ("doc", "Word 97–2003"),
        ("rtf", "Rich Text"),
    ]),
    (OfficeGroup::Sheet, &[
        ("ods", "OpenDocument Spreadsheet"),
        ("xlsx", "Excel"),
        ("xls", "Excel 97–2003"),
        ("csv", "CSV"),
    ]),
    (OfficeGroup::Slides, &[
        ("odp", "OpenDocument Presentation"),
        ("pptx", "PowerPoint"),
        ("ppt", "PowerPoint 97–2003"),
    ]),
    (OfficeGroup::Drawing, &[("odg", "OpenDocument Drawing")]),
];

#[derive(Clone, Copy)]
enum OfficeGroup {
    Text,
    Sheet,
    Slides,
    Drawing,
}

fn office_submenu_html(txt: &Texts) -> String {
    let mut items = String::new();
    for (group, formats) in OFFICE_FORMATS {
        let (label, icon) = match group {
            OfficeGroup::Text => (txt.office_group_text, DOC_ICON_SVG),
            OfficeGroup::Sheet => (txt.office_group_sheet, SHEET_ICON_SVG),
            OfficeGroup::Slides => (txt.office_group_slides, SLIDES_ICON_SVG),
            OfficeGroup::Drawing => (txt.office_group_drawing, DRAW_ICON_SVG),
        };
        items.push_str(&format!("<div class=\"menu-group-label\">{}</div>", html_escape(label)));
        for (ext, name) in formats.iter() {
            let title = format!("{name} (.{ext})");
            items.push_str(&format!(
                "<button type=\"button\" class=\"menu-item\" role=\"menuitem\" onclick=\"openCreateModal('office','{ext}','{}')\">{icon}<span>{}</span><span class=\"menu-ext\">.{ext}</span></button>",
                html_escape(&title),
                html_escape(name),
            ));
        }
    }
    format!(
        "<div class=\"submenu-wrap\" onmouseenter=\"positionSubmenu(this)\">\
           <button type=\"button\" class=\"menu-item\" aria-haspopup=\"true\" aria-expanded=\"false\" onclick=\"toggleSubmenu(event,this)\">{OFFICE_ICON_SVG}<span>{}</span><span class=\"sub-caret\">{CHEVRON_RIGHT_SVG}</span></button>\
           <div class=\"submenu\" role=\"menu\">{items}</div>\
         </div>",
        html_escape(txt.office_label)
    )
}

const GRID_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/></svg>"##;
const STAR_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/></svg>"##;
const STAR_FILLED_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="16" height="16" fill="#F59F00" stroke="#F59F00" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" style="flex-shrink:0" aria-hidden="true"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2"/></svg>"##;

fn folder_icon_colored(color: &str) -> String {
    let c = html_escape(color);
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 24 24\" width=\"22\" height=\"22\" style=\"flex-shrink:0\" aria-hidden=\"true\">\
         <path d=\"M3 6a2 2 0 0 1 2-2h4.6l2 2H19a2 2 0 0 1 2 2v1H3V6z\" fill=\"{c}\"/>\
         <rect x=\"2\" y=\"8\" width=\"20\" height=\"12\" rx=\"2.5\" fill=\"{c}\" fill-opacity=\"0.22\" stroke=\"{c}\" stroke-width=\"1.4\"/>\
         </svg>"
    )
}

fn shell_page(
    title: &str,
    me: Option<&MeInfo>,
    spaces: &[SpaceInfo],
    lang: Lang,
    active_nav: &str,
    body_html: &str,
) -> String {
    shell_page_with_app(title, me, spaces, lang, active_nav, body_html, "drive", None)
}

#[allow(clippy::too_many_arguments)]
fn shell_page_with_app(
    title: &str,
    me: Option<&MeInfo>,
    spaces: &[SpaceInfo],
    lang: Lang,
    active_nav: &str,
    body_html: &str,
    active_app: &str,
    custom_nav: Option<&str>,
) -> String {
    let txt = t(lang);
    let title_esc = html_escape(title);
    let version = env!("CARGO_PKG_VERSION");
    let initials = me
        .map(|m| m.username.chars().take(2).collect::<String>().to_ascii_uppercase())
        .unwrap_or_default();
    let profile_menu_html = if let Some(m) = me {
        let disp = if m.display_name.trim().is_empty() { &m.username } else { &m.display_name };
        let avatar_inner = if m.has_avatar {
            format!("<img src=\"/api/avatar/{}\" alt=\"\"/>", urlencoding::encode(&m.user_id))
        } else {
            html_escape(&initials)
        };
        let prof_act = if active_nav == "profile" { " active" } else { "" };
        let set_act = if active_nav == "settings" { " active" } else { "" };
        let docs_item = m
            .docs_url
            .as_deref()
            .filter(|u| is_safe_http_url(u))
            .map(|u| {
                let lbl = match lang {
                    Lang::De => "Dokumentation",
                    Lang::En => "Documentation",
                };
                format!(
                    "<a class=\"menu-item\" href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{GLOBE_ICON_SVG}{lbl}</a>",
                    html_escape(u)
                )
            })
            .unwrap_or_default();
        format!(
            "<div class=\"menu-wrap\">\
               <button type=\"button\" class=\"avatar\" onclick=\"toggleProfileMenu(event)\" title=\"{}\" aria-label=\"{}\">{avatar_inner}</button>\
               <div id=\"profile-menu\" class=\"dropdown-menu profile-menu\">\
                 <div style=\"padding:.45rem .75rem;border-bottom:1px solid var(--oc-border)\">\
                   <div style=\"font-weight:600;font-size:.9rem\">{}</div>\
                   <div class=\"muted\" style=\"font-size:.78rem\">@{}</div>\
                 </div>\
                 <a class=\"menu-item{prof_act}\" href=\"/profile\">{USER_ICON_SVG}{}</a>\
                 <a class=\"menu-item{set_act}\" href=\"/settings\">{SETTINGS_ICON_SVG}{}</a>\
                 {docs_item}\
                 <form method=\"post\" action=\"/logout\" style=\"margin:0\">\
                   <button class=\"menu-item\" style=\"color:var(--oc-danger)\" type=\"submit\">{LOGOUT_ICON_SVG}{}</button>\
                 </form>\
               </div>\
             </div>",
            html_escape(disp), txt.profile_title, html_escape(disp), html_escape(&m.username),
            txt.profile_title, txt.settings_title, txt.logout_btn,
        )
    } else {
        String::new()
    };
    let admin_nav = if me.map(|m| m.role == "admin").unwrap_or(false) {
        let act = if active_nav == "admin" { "active" } else { "" };
        format!(
            "<hr class=\"nav-sep\"/><a class=\"nav-item {act}\" href=\"/admin\">{ADMIN_ICON_SVG}<span>{}</span></a>",
            txt.admin_link
        )
    } else {
        String::new()
    };
    let details_top_btn = if me.is_some() {
        format!(
            "<button type=\"button\" class=\"top-link\" onclick=\"toggleDetails()\" title=\"{}\" aria-label=\"{}\">{SIDEBAR_ICON_SVG}</button>",
            txt.details_title, txt.details_title
        )
    } else {
        String::new()
    };
    let brand_inner = "<span><b>Mokka</b> <span class=\"wave\">Barista</span></span>";
    let main_shell = if me.is_some() {
        let files_act = if active_nav == "files" { "active" } else { "" };
        let fav_act = if active_nav == "favorites" { "active" } else { "" };
        let shared_act = if active_nav == "shared" { "active" } else { "" };
        let trash_act = if active_nav == "trash" { "active" } else { "" };
        let trash_label = browser_text(lang, "trash");
        let trash_icon = browser::TRASH_NAV_ICON_SVG;
        let usage_html = format!(
            "<div class=\"side-usage\" id=\"side-usage\" hidden data-tpl=\"{}\" data-lang=\"{}\">\
               <div class=\"su-head\">{DRIVE_ICON_SVG}<span>{}</span></div><div class=\"su-text\" id=\"su-text\"></div>\
             </div>",
            html_escape(browser_text(lang, "storage_used")),
            lang.code(),
            browser_text(lang, "storage"),
        );
        let settings_nav_act = if active_nav == "settings" { " active" } else { "" };
        let settings_label = txt.settings_title;
        let mut spaces_nav = String::new();
        for sp in spaces {
            let sp_icon = folder_icon_colored(&sp.color);
            let sp_href = browse_href(&sp.root_path);
            let sp_name = html_escape(&sp.name);
            let sp_share = format!(
                "/shares/{}?path={}",
                urlencoding::encode(&sp.root_id),
                urlencoding::encode(&sp.root_path)
            );
            spaces_nav.push_str(&format!(
                "<div style=\"display:flex;align-items:center;gap:.2rem\">\
                   <a class=\"nav-item\" style=\"flex:1;min-width:0\" href=\"{sp_href}\" data-drop=\"{}\">{sp_icon}<span style=\"overflow:hidden;text-overflow:ellipsis;white-space:nowrap\">{sp_name}</span></a>\
                   <a class=\"icon-btn\" href=\"{sp_share}\" title=\"{}\" aria-label=\"{}\">{SHARE_ICON_SVG}</a>\
                 </div>",
                html_escape(&sp.root_path), txt.shares_btn, txt.shares_btn
            ));
        }
        let app_switcher_html = {
            let mut apps_list = me.map(|m| m.apps.clone()).unwrap_or_default();
            if !apps_list.iter().any(|a| a.id == "drive") {
                apps_list.insert(
                    0,
                    AppInfo {
                        id: "drive".to_string(),
                        kind: AppKind::Builtin,
                        name: "Files".to_string(),
                        url: "/".to_string(),
                        icon: "folder".to_string(),
                        sort_order: 0,
                        always_enabled: true,
                    },
                );
            }
            let mut tiles = String::new();
            for app in &apps_list {
                let label = match app.id.as_str() {
                    "drive" => match lang {
                        Lang::De => "Dateien",
                        Lang::En => "Files",
                    },
                    "tasks" => match lang {
                        Lang::De => "Aufgaben",
                        Lang::En => "Tasks",
                    },
                    "notes" => match lang {
                        Lang::De => "Notizen",
                        Lang::En => "Notes",
                    },
                    _ => app.name.as_str(),
                };
                let ic = app_icon_svg(&app.icon);
                let act = if app.id == active_app { " active" } else { "" };
                if app.kind == AppKind::External {
                    if !is_safe_http_url(&app.url) {
                        continue;
                    }
                    tiles.push_str(&format!(
                        "<a class=\"app-tile\" href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\" role=\"menuitem\">\
                           <span class=\"app-tile-ic\">{ic}</span><span class=\"app-tile-name\">{}</span>\
                         </a>",
                        html_escape(&app.url),
                        html_escape(label)
                    ));
                } else {
                    tiles.push_str(&format!(
                        "<a class=\"app-tile{act}\" href=\"{}\" role=\"menuitem\">\
                           <span class=\"app-tile-ic\">{ic}</span><span class=\"app-tile-name\">{}</span>\
                         </a>",
                        html_escape(&app.url),
                        html_escape(label)
                    ));
                }
            }
            format!(
                "<div class=\"menu-wrap app-switcher\">\
                   <button type=\"button\" id=\"app-switcher-btn\" class=\"icon-btn\" onclick=\"toggleAppMenu(event)\" title=\"Apps\" aria-label=\"Apps\" aria-haspopup=\"true\" aria-expanded=\"false\">{APP_GRID_ICON_SVG}</button>\
                   <div id=\"app-switcher-menu\" class=\"dropdown-menu app-menu\" role=\"menu\">{tiles}</div>\
                 </div>"
            )
        };
        let nav_inner = if let Some(cn) = custom_nav {
            format!("{cn}{admin_nav}")
        } else {
            format!(
                "<a class=\"nav-item {files_act}\" href=\"/\" data-drop=\"/\">{NAV_FOLDER_ICON_SVG}<span>{}</span></a>\
                 <a class=\"nav-item {fav_act}\" href=\"/favorites\">{STAR_ICON_SVG}<span>{}</span></a>\
                 <a class=\"nav-item {shared_act}\" href=\"/shared\">{SHARE_ICON_SVG}<span>{}</span></a>\
                 <a class=\"nav-item {trash_act}\" href=\"/trash\" data-drop-trash=\"1\">{trash_icon}<span>{trash_label}</span></a>\
                 <hr class=\"nav-sep\"/>\
                 <div class=\"nav-label\">{}</div>\
                 {spaces_nav}\
                 {admin_nav}",
                txt.personal_space, txt.favorites_label, txt.shares_btn, txt.spaces_section
            )
        };
        let search_action = match active_app {
            "tasks" => "/tasks",
            "notes" => "/notes",
            _ => "/",
        };
        let brand_href = search_action;
        let side_usage_block = if active_app == "drive" { usage_html } else { String::new() };
        format!(
            "<div class=\"app\">\
               <aside class=\"side\" id=\"side\">\
                 <div class=\"side-head\">\
                   <a class=\"brand\" href=\"{brand_href}\" aria-label=\"Mokka Barista\">{LOGO_SVG}{brand_inner}</a>\
                   <button type=\"button\" class=\"side-toggle\" onclick=\"document.getElementById('side').classList.toggle('open')\" aria-label=\"Menu\">{MENU_ICON_SVG}</button>\
                 </div>\
                 <div class=\"side-body\">\
                   <nav class=\"nav-list\">\
                     {nav_inner}\
                   </nav>\
                   <div class=\"side-foot\">\
                     {side_usage_block}\
                     <a class=\"nav-item{settings_nav_act}\" href=\"/settings\">{SETTINGS_ICON_SVG}<span>{settings_label}</span></a>\
                     <form method=\"post\" action=\"/logout\"><button class=\"nav-item\" type=\"submit\">{LOGOUT_ICON_SVG}<span>{}</span></button></form>\
                     <div class=\"sidebar-footer\">Mokka Barista Web UI · v{version}</div>\
                   </div>\
                 </div>\
               </aside>\
               <div class=\"content\">\
                 <header class=\"top-bar\">\
                   <form class=\"search-pill\" method=\"get\" action=\"{search_action}\" role=\"search\">\
                     {SEARCH_ICON_SVG}\
                     <input name=\"q\" placeholder=\"{}\" aria-label=\"{}\"/>\
                     <button class=\"search-btn\" type=\"submit\">{}</button>\
                   </form>\
                   <div class=\"top-actions\">{details_top_btn}{app_switcher_html}{profile_menu_html}</div>\
                 </header>\
                 <div class=\"workspace-frame\"><main class=\"main-panel\">{body_html}</main></div>\
               </div>\
             </div>\
             <div id=\"space-modal\" class=\"modal-backdrop\" onclick=\"if(event.target===this)this.classList.remove('open')\">\
               <div class=\"modal-card\">\
                 <h3>{}</h3>\
                 <form method=\"post\" action=\"/actions/spaces\" style=\"display:flex;flex-direction:column;gap:.75rem\">\
                   <input type=\"text\" name=\"name\" placeholder=\"{}\" required/>\
                   <label style=\"display:flex;align-items:center;gap:.6rem;font-size:.86rem\">\
                     <span>{}</span>\
                     <input type=\"color\" name=\"color\" value=\"#3EE6B0\" style=\"width:44px;height:32px;padding:2px;border:1px solid var(--oc-border);border-radius:6px\"/>\
                   </label>\
                   <div class=\"modal-actions\">\
                     <button type=\"button\" class=\"btn-outline\" onclick=\"document.getElementById('space-modal').classList.remove('open')\">{}</button>\
                     <button type=\"submit\" class=\"btn-primary\">{}</button>\
                   </div>\
                 </form>\
               </div>\
             </div>",
            txt.logout_btn,
            txt.search_placeholder, txt.search_btn, txt.search_btn,
            txt.new_space_btn, txt.space_name_placeholder, txt.space_color_label, txt.cancel_btn, txt.ok_btn,
        )
    } else {
        format!(
            "<main class=\"auth-wrap\">\
               <a class=\"auth-brand\" href=\"/\" aria-label=\"Mokka Barista\">{LOGO_SVG}{brand_inner}</a>\
               {body_html}\
               <div class=\"auth-langs\">\
                 <a class=\"top-link\" href=\"/login?lang=en\">EN</a>\
                 <a class=\"top-link\" href=\"/login?lang=de\">DE</a>\
               </div>\
             </main>"
        )
    };

    let theme_js = r#"
(function(){
  var pref = localStorage.getItem('mokka_theme_pref') || 'auto';
  var sysDark = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches;
  var mode = (pref === 'dark' || (pref === 'auto' && sysDark)) ? 'dark' : 'light';
  document.documentElement.setAttribute('data-mode', mode);
})();
function applyThemePref(pref){
  localStorage.setItem('mokka_theme_pref', pref);
  var sysDark = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches;
  var mode = (pref === 'dark' || (pref === 'auto' && sysDark)) ? 'dark' : 'light';
  document.documentElement.setAttribute('data-mode', mode);
}
function toggleProfileMenu(e){
  if (e) e.stopPropagation();
  closeCtxMenus();
  var pm = document.getElementById('profile-menu');
  if (pm) pm.classList.toggle('open');
}
function toggleCtxMenu(e, btn){
  if (e) e.stopPropagation();
  var wrap = btn ? btn.closest('.menu-wrap') : null;
  var m = wrap ? wrap.querySelector('.ctx-menu') : null;
  var wasOpen = m && m.classList.contains('open');
  closeCtxMenus();
  if (m && !wasOpen) m.classList.add('open');
}
function closeCtxMenus(){
  document.querySelectorAll('.dropdown-menu.open, .submenu-wrap.open').forEach(function(el){ el.classList.remove('open'); });
  var ab = document.getElementById('app-switcher-btn');
  if (ab) ab.setAttribute('aria-expanded', 'false');
}
function toggleAppMenu(e){
  if (e) e.stopPropagation();
  var m = document.getElementById('app-switcher-menu');
  var b = document.getElementById('app-switcher-btn');
  var wasOpen = m && m.classList.contains('open');
  closeCtxMenus();
  if (m && !wasOpen) {
    m.classList.add('open');
    if (b) b.setAttribute('aria-expanded', 'true');
  }
}
document.addEventListener('click', function(e){
  if (!e.target.closest('.menu-wrap')) closeCtxMenus();
});
document.addEventListener('keydown', function(e){
  if (e.key === 'Escape') closeCtxMenus();
});
if (window.navigator && window.navigator.standalone) {
  document.documentElement.classList.add('is-standalone');
}
function openSpaceModal(){
  var sm = document.getElementById('space-modal');
  if (sm) sm.classList.add('open');
}
function loadUsage(){
  var box = document.getElementById('side-usage');
  if (!box) return;
  fetch('/api/usage', { credentials: 'same-origin' }).then(function(r){ return r.ok ? r.json() : null; }).then(function(u){
    if (!u || typeof u.bytes !== 'number') return;
    var b = u.bytes, units = ['B', 'KB', 'MB', 'GB', 'TB'], i = 0;
    while (b >= 1024 && i < units.length - 1) { b /= 1024; i++; }
    var num = i === 0 ? String(b) : (b >= 10 ? b.toFixed(0) : b.toFixed(1));
    if (box.dataset.lang === 'de') num = num.replace('.', ',');
    document.getElementById('su-text').textContent = box.dataset.tpl.replace('{size}', num + ' ' + units[i]).replace('{n}', u.files.toLocaleString(box.dataset.lang));
    box.hidden = false;
  }).catch(function(){});
}
document.addEventListener('DOMContentLoaded', loadUsage);
function toggleDetails(force){
  var p = document.getElementById('details-panel');
  if (!p) return;
  var open = (typeof force === 'boolean') ? force : !p.classList.contains('open');
  p.classList.toggle('open', open);
  localStorage.setItem('mokka_details_open', open ? '1' : '0');
}
"#;

    let pwa_app_title = match (active_app, lang) {
        ("tasks", Lang::De) => "Aufgaben",
        ("tasks", Lang::En) => "Tasks",
        ("notes", Lang::De) => "Notizen",
        ("notes", Lang::En) => "Notes",
        (_, Lang::De) => "Dateien",
        (_, Lang::En) => "Files",
    };
    format!(
        "<!doctype html><html lang=\"{}\">\
        <head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
        <meta name=\"theme-color\" content=\"#0B2545\">\
        <meta name=\"apple-mobile-web-app-capable\" content=\"yes\">\
        <meta name=\"apple-mobile-web-app-status-bar-style\" content=\"default\">\
        <meta name=\"apple-mobile-web-app-title\" content=\"{pwa_app_title}\">\
        <link rel=\"icon\" href=\"/apps/{active_app}/favicon.ico\" sizes=\"32x32\"/>\
        <link rel=\"icon\" type=\"image/svg+xml\" href=\"/apps/{active_app}/favicon.svg\"/>\
        <link rel=\"apple-touch-icon\" sizes=\"180x180\" href=\"/apps/{active_app}/apple-touch-icon.png\"/>\
        <link rel=\"manifest\" href=\"/apps/{active_app}/manifest.webmanifest\"/>\
        <link rel=\"preload\" href=\"/assets/fonts/geist-latin.woff2\" as=\"font\" type=\"font/woff2\" crossorigin/>\
        <title>{title_esc} — Mokka Barista</title><style>{THEME_CSS}{browser_css}</style><script>{theme_js}</script></head>\
        <body>{main_shell}</body></html>",
        txt.html_lang,
        browser_css = browser::BROWSER_CSS,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_tasks_html(
    me: &MeInfo,
    overview: &TaskListsOverview,
    tasks_list: &[TaskItem],
    all_tags: &[String],
    view: Option<&str>,
    list_id: Option<&str>,
    filter_q: &str,
    filter_tag: &str,
    filter_prio: &str,
    filter_sort: &str,
    show_completed: bool,
) -> String {
    let lang = Lang::from_code(&me.lang);
    let page_title = match lang {
        Lang::De => "Aufgaben",
        Lang::En => "Tasks",
    };
    let nav = tasks::render_tasks_sidebar(overview, view, list_id, lang);
    let body = tasks::render_tasks_main(
        me,
        overview,
        tasks_list,
        all_tags,
        view,
        list_id,
        filter_q,
        filter_tag,
        filter_prio,
        filter_sort,
        show_completed,
        lang,
    );
    shell_page_with_app(
        page_title,
        Some(me),
        &[],
        lang,
        "tasks",
        &body,
        "tasks",
        Some(&nav),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn render_notes_html(
    me: &MeInfo,
    overview: &NoteFoldersOverview,
    notes_list: &[NoteSummary],
    active_note: Option<&NoteDetail>,
    active_view: Option<&str>,
    active_folder_id: Option<&str>,
    active_tag: &str,
) -> String {
    let lang = Lang::from_code(&me.lang);
    let page_title = match lang {
        Lang::De => "Notizen",
        Lang::En => "Notes",
    };
    let nav = notes::render_notes_sidebar(overview, active_view, active_folder_id, active_tag, lang);
    let body = notes::render_notes_main(
        overview,
        notes_list,
        active_note,
        active_view,
        active_folder_id,
        lang,
    );
    shell_page_with_app(
        page_title,
        Some(me),
        &[],
        lang,
        "notes",
        &body,
        "notes",
        Some(&nav),
    )
}

pub fn render_login_html(lang: Lang, invalid_creds: bool, next: &str) -> String {
    let txt = t(lang);
    let next_esc = html_escape(next);
    let err_html = if invalid_creds {
        format!("<p class=\"err\">{}</p>", txt.invalid_creds)
    } else {
        String::new()
    };
    let body = format!(
        "<div class=\"login-card\">\
        <h1 style=\"margin-top:0\">{}</h1>\
        <p class=\"muted\">{}</p>\
        {err_html}\
        <form method=\"post\" action=\"/login\" style=\"display:flex;flex-direction:column;gap:.75rem\">\
          <input type=\"hidden\" name=\"next\" value=\"{next_esc}\"/>\
          <input class=\"oc-input\" name=\"username\" placeholder=\"{}\" required/>\
          <input class=\"oc-input\" type=\"password\" name=\"password\" placeholder=\"{}\" required/>\
          <button class=\"btn-primary\" style=\"justify-content:center\" type=\"submit\">{}</button>\
        </form></div>",
        txt.login_title, txt.login_subtitle, txt.username, txt.password, txt.login_btn
    );
    shell_page(txt.login_title, None, &[], lang, "", &body)
}

pub fn render_directory_html(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    current_path: &str,
    entries: &[DavEntry],
    fav_ids: &HashSet<String>,
    visual_enabled: bool,
) -> String {
    render_browser_inner(me, spaces, current_path, entries, fav_ids, false, visual_enabled)
}

pub fn render_favorites_html(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    entries: &[DavEntry],
    fav_ids: &HashSet<String>,
) -> String {
    render_browser_inner(me, spaces, "/favorites", entries, fav_ids, true, false)
}

fn render_browser_inner(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    current_path: &str,
    entries: &[DavEntry],
    fav_ids: &HashSet<String>,
    is_favorites_view: bool,
    visual_enabled: bool,
) -> String {
    browser::render_browser(
        me,
        spaces,
        current_path,
        entries,
        fav_ids,
        is_favorites_view,
        visual_enabled,
    )
}

pub fn render_shared_list_html(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    items: &[SharedItem],
    targets: &ShareTargets,
) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let mut rows = String::new();
    for item in items {
        let name_esc = html_escape(&item.node.name);
        let display_path = html_escape(&format_display_path(&item.node.path, spaces));
        let target_name = html_escape(&resolve_target_name(
            item.share.target_kind,
            &item.share.target_id,
            targets,
        ));
        let share_url = format!(
            "/shares/{}?path={}",
            urlencoding::encode(&item.node.id),
            urlencoding::encode(&item.node.path)
        );
        rows.push_str(&format!(
            "<tr><td><a href=\"{share_url}\">{name_esc}</a></td>\
             <td class=\"muted\">{display_path}</td>\
             <td>{}</td><td>{target_name}</td><td>{}</td>\
             <td><a class=\"chip-action\" href=\"{share_url}\">{}</a></td></tr>",
            item.share.target_kind.as_str(),
            item.share.permission.as_str(),
            txt.shares_btn
        ));
    }
    if rows.is_empty() {
        rows.push_str(&format!("<tr><td colspan=\"6\" class=\"muted\">{}</td></tr>", txt.no_shared));
    }
    let body = format!(
        "<h2>{}</h2>\
        <table><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>{rows}</tbody></table>",
        txt.shared_title, txt.col_name, txt.col_path, txt.col_type, txt.col_target, txt.col_perm, txt.col_actions
    );
    shell_page(txt.shares_btn, Some(me), spaces, lang, "shared", &body)
}

fn resolve_target_name(kind: ShareTargetKind, target_id: &str, targets: &ShareTargets) -> String {
    match kind {
        ShareTargetKind::User => targets
            .users
            .iter()
            .find(|u| u.id == target_id)
            .map(|u| {
                if u.display_name.trim().is_empty() {
                    u.username.clone()
                } else {
                    u.display_name.clone()
                }
            })
            .unwrap_or_else(|| target_id.to_string()),
        ShareTargetKind::Group => targets
            .groups
            .iter()
            .find(|g| g.id == target_id)
            .map(|g| g.name.clone())
            .unwrap_or_else(|| target_id.to_string()),
    }
}

fn format_display_path(raw_path: &str, spaces: &[SpaceInfo]) -> String {
    if let Some(sp) = spaces.iter().find(|s| {
        raw_path == s.root_path || raw_path.starts_with(&format!("{}/", s.root_path))
    }) {
        let tail = raw_path
            .strip_prefix(&sp.root_path)
            .unwrap_or("")
            .trim_start_matches('/');
        if tail.is_empty() {
            sp.name.clone()
        } else {
            format!("{}/{}", sp.name, tail)
        }
    } else {
        raw_path.to_string()
    }
}

pub fn render_shares_html(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    node_id: &str,
    path: &str,
    shares: &[ShareEntry],
    targets: &ShareTargets,
) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let nid_esc = html_escape(node_id);
    let path_esc = html_escape(path);
    let display_path = html_escape(&format_display_path(path, spaces));
    let mut rows = String::new();
    for s in shares {
        let sid_esc = html_escape(&s.id);
        let target_name = resolve_target_name(s.target_kind, &s.target_id, targets);
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>\
             <form method=\"post\" action=\"/actions/unshare\" style=\"margin:0\">\
             <input type=\"hidden\" name=\"node_id\" value=\"{nid_esc}\"/>\
             <input type=\"hidden\" name=\"share_id\" value=\"{sid_esc}\"/>\
             <input type=\"hidden\" name=\"path\" value=\"{path_esc}\"/>\
             <button type=\"submit\" class=\"btn-danger\">{}</button></form></td></tr>",
            s.target_kind.as_str(), html_escape(&target_name), s.permission.as_str(), txt.remove_btn
        ));
    }
    let mut target_opts = String::new();
    for u in &targets.users {
        target_opts.push_str(&format!("<option value=\"{}\">{}: {}</option>", html_escape(&u.id), txt.user_label, html_escape(&u.username)));
    }
    for g in &targets.groups {
        target_opts.push_str(&format!("<option value=\"{}\">{}: {}</option>", html_escape(&g.id), txt.group_label, html_escape(&g.name)));
    }
    let body = format!(
        "<p><a class=\"chip-action\" href=\"/\">&larr; {}</a></p>\
        <h2 style=\"margin-top:.5rem\">{} {display_path}</h2>\
        <form method=\"post\" action=\"/actions/share\" class=\"inline-panel\">\
          <input type=\"hidden\" name=\"node_id\" value=\"{nid_esc}\"/>\
          <input type=\"hidden\" name=\"path\" value=\"{path_esc}\"/>\
          <select name=\"target_kind\"><option value=\"user\">{}</option><option value=\"group\">{}</option></select>\
          <select name=\"target_id\">{target_opts}</select>\
          <select name=\"permission\"><option value=\"read\">{}</option><option value=\"write\">{}</option></select>\
          <button class=\"btn-primary\" type=\"submit\">{}</button>\
        </form>\
        <table><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>{rows}</tbody></table>",
        txt.back_btn, txt.shares_for, txt.user_label, txt.group_label, txt.perm_read, txt.perm_write, txt.share_btn,
        txt.col_type, txt.col_target, txt.col_perm, txt.col_actions
    );
    shell_page(txt.shares_btn, Some(me), spaces, lang, "files", &body)
}

/// Initials for an avatar: first letters of the first two name words.
fn initials_for(display_name: &str, username: &str) -> String {
    let words: Vec<&str> = display_name.split_whitespace().collect();
    let raw: String = if words.len() >= 2 {
        words.iter().take(2).filter_map(|w| w.chars().next()).collect()
    } else {
        let base = if display_name.trim().is_empty() { username } else { display_name.trim() };
        base.chars().take(2).collect()
    };
    html_escape(&raw.to_uppercase())
}

fn admin_avatar(u: &AdminUserSummary) -> String {
    if u.has_avatar {
        format!(
            "<span class=\"avatar\"><img src=\"/api/avatar/{}\" alt=\"\" loading=\"lazy\"/></span>",
            urlencoding::encode(&u.user.id)
        )
    } else {
        format!("<span class=\"avatar\">{}</span>", initials_for(&u.user.display_name, &u.user.username))
    }
}

fn shown_name(u: &UserAccount) -> &str {
    if u.display_name.trim().is_empty() { &u.username } else { &u.display_name }
}

/// Only hex colors reach a style attribute.
fn css_color(raw: &str) -> &str {
    let hex = raw.strip_prefix('#').unwrap_or("");
    if matches!(hex.len(), 3 | 6 | 8) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        raw
    } else {
        "#143642"
    }
}

fn relative_time(ts: i64, lang: Lang, a: &AdminTexts) -> String {
    if ts <= 0 {
        return a.never.to_string();
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(ts);
    let d = (now - ts).max(0);
    if d < 60 {
        a.just_now.to_string()
    } else if d < 3_600 {
        a.minutes_ago.replace("{n}", &(d / 60).to_string())
    } else if d < 86_400 {
        a.hours_ago.replace("{n}", &(d / 3_600).to_string())
    } else if d < 2 * 86_400 {
        a.yesterday.to_string()
    } else if d < 30 * 86_400 {
        a.days_ago.replace("{n}", &(d / 86_400).to_string())
    } else {
        format_mtime(ts, lang).split(", ").take(if lang == Lang::En { 2 } else { 1 }).collect::<Vec<_>>().join(", ")
    }
}

fn role_choices(name: &str, a: &AdminTexts, checked: &str) -> String {
    let mut out = String::from("<div class=\"choice-grid two\">");
    for (value, icon, label, desc) in [
        ("user", USER_ICON_SVG, a.role_user, a.role_user_desc),
        ("admin", ADMIN_ICON_SVG, a.role_admin, a.role_admin_desc),
    ] {
        let chk = if value == checked { " checked" } else { "" };
        out.push_str(&format!(
            "<label class=\"choice inline\"><input type=\"radio\" class=\"sr-only\" name=\"{name}\" value=\"{value}\"{chk}/>\
               <span class=\"choice-ic\">{icon}</span>\
               <span class=\"choice-text\"><span>{label}</span><span class=\"hint\">{desc}</span></span>\
               <span class=\"choice-check\">{CHECK_ICON_SVG}</span></label>"
        ));
    }
    out.push_str("</div>");
    out
}

fn lang_choices(checked: &str) -> String {
    let mut out = String::from("<div class=\"choice-grid two\">");
    for (code, label) in [("en", "English"), ("de", "Deutsch")] {
        let chk = if code == checked { " checked" } else { "" };
        out.push_str(&format!(
            "<label class=\"choice inline\"><input type=\"radio\" class=\"sr-only\" name=\"lang\" value=\"{code}\"{chk}/>\
               <span class=\"lang-code\">{}</span><span class=\"choice-text\"><span>{label}</span></span>\
               <span class=\"choice-check\">{CHECK_ICON_SVG}</span></label>",
            code.to_uppercase()
        ));
    }
    out.push_str("</div>");
    out
}

fn admin_pw_fields(prefix: &str, a: &AdminTexts) -> String {
    format!(
        "<div class=\"field\"><label for=\"{prefix}-pw\">{}</label>\
           <div class=\"pw-row\"><div class=\"pw-field\">\
             <input type=\"password\" id=\"{prefix}-pw\" name=\"password\" autocomplete=\"new-password\" minlength=\"{min}\" required oninput=\"checkMatch(this.form)\"/>\
             <button type=\"button\" class=\"icon-btn\" onclick=\"togglePw('{prefix}-pw',this)\" title=\"{show}\" aria-label=\"{show}\" aria-pressed=\"false\">{WYSIWYG_ICON_SVG}</button>\
           </div><button type=\"button\" class=\"btn-outline\" onclick=\"genPw('{prefix}-pw','{prefix}-pw2')\">{SPARK_ICON_SVG}{}</button></div>\
           <span class=\"hint\">{}</span></div>\
         <div class=\"field\"><label for=\"{prefix}-pw2\">{}</label>\
           <div class=\"pw-field\"><input type=\"password\" id=\"{prefix}-pw2\" name=\"confirm_password\" autocomplete=\"new-password\" required oninput=\"checkMatch(this.form)\"/></div></div>",
        a.f_password,
        a.generate_pw,
        a.pw_hint.replace("{n}", &crate::MIN_PASSWORD_LEN.to_string()),
        a.f_password_confirm,
        min = crate::MIN_PASSWORD_LEN,
        show = a.show_pw,
    )
}

fn modal(id: &str, wide: bool, title: &str, desc_id: &str, desc: &str, inner: &str) -> String {
    let cls = if wide { "modal-card wide" } else { "modal-card" };
    format!(
        "<div class=\"modal-backdrop\" id=\"{id}\" onclick=\"if(event.target===this)closeModals()\">\
           <div class=\"{cls}\" role=\"dialog\" aria-modal=\"true\" aria-labelledby=\"{id}-title\">\
             <h3 id=\"{id}-title\">{title}</h3><p class=\"modal-desc\" id=\"{desc_id}\">{desc}</p>{inner}\
           </div></div>"
    )
}

fn modal_actions(a: &AdminTexts, submit: &str, danger: bool, submit_id: &str) -> String {
    let cls = if danger { "btn-danger" } else { "btn-primary" };
    let id_attr = if submit_id.is_empty() { String::new() } else { format!(" id=\"{submit_id}\"") };
    format!(
        "<div class=\"modal-actions\"><button type=\"button\" class=\"btn-outline\" onclick=\"closeModals()\">{}</button>\
           <button type=\"submit\" class=\"{cls}\"{id_attr}>{submit}</button></div>",
        a.cancel
    )
}

pub fn render_admin_html(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    overview: &AdminOverview,
    search_status: Option<&SearchIndexStatus>,
    mcp_audit: &[McpAuditEntry],
    health: Option<&mokkabarista_core::health::SystemHealthReport>,
    tab: &str,
    status: Option<&str>,
) -> String {
    let lang = Lang::from_code(&me.lang);
    let a = admin_t(lang);
    let users = &overview.users;
    let active_admins = users
        .iter()
        .filter(|u| u.user.active && u.user.role.as_str() == "admin")
        .count();
    let active_users = users.iter().filter(|u| u.user.active).count();
    let total_bytes: u64 = users.iter().map(|u| u.storage_bytes).sum();
    let memberships: usize = overview.groups.iter().map(|g| g.members.len()).sum();
    let user_by_id = |id: &str| users.iter().find(|u| u.user.id == id);

    let stat = |icon: &str, label: &str, value: String, sub: String| {
        format!(
            "<div class=\"stat-card\"><div class=\"stat-head\"><span>{label}</span>{icon}</div>\
               <div class=\"stat-value\">{value}</div><div class=\"stat-sub\">{sub}</div></div>"
        )
    };
    let search_card = if let Some(ss) = search_status {
        let lbl = match lang {
            Lang::De => "Suchindex",
            Lang::En => "Search index",
        };
        let vis_part = if ss.extractors.visual {
            match lang {
                Lang::De => format!(" · KI: an ({})", ss.visual_indexed),
                Lang::En => format!(" · AI: on ({})", ss.visual_indexed),
            }
        } else {
            String::new()
        };
        let sub = match lang {
            Lang::De => format!(
                "{} in Warteschlange · {} Fehler · OCR: {}{vis_part}",
                ss.queued,
                ss.failed,
                if ss.extractors.ocr { "an" } else { "aus" }
            ),
            Lang::En => format!(
                "{} queued · {} failed · OCR: {}{vis_part}",
                ss.queued,
                ss.failed,
                if ss.extractors.ocr { "on" } else { "off" }
            ),
        };
        stat(DRIVE_ICON_SVG, lbl, ss.indexed.to_string(), sub)
    } else {
        String::new()
    };
    let stats = format!(
        "<div class=\"stat-grid\">{}{}{}{}{}</div>",
        stat(USER_ICON_SVG, a.stat_users, users.len().to_string(), a.stat_active.replace("{n}", &active_users.to_string())),
        stat(USERS_ICON_SVG, a.stat_groups, overview.groups.len().to_string(), a.stat_groups_sub.replace("{n}", &memberships.to_string())),
        stat(LAYERS_ICON_SVG, a.stat_spaces, overview.spaces.len().to_string(), a.stat_spaces_sub.to_string()),
        stat(DRIVE_ICON_SVG, a.stat_storage, format_size(total_bytes), a.stat_storage_sub.to_string()),
        search_card,
    );

    let tab_link = |key: &str, label: &str, count: usize| {
        let cls = if key == tab { "tab active" } else { "tab" };
        let cur = if key == tab { " aria-current=\"page\"" } else { "" };
        format!("<a class=\"{cls}\" href=\"/admin?tab={key}\"{cur}>{label}<span class=\"count\">{count}</span></a>")
    };
    let health_tab_label = match lang {
        Lang::De => "Systemzustand",
        Lang::En => "System Health",
    };
    let health_cls = if tab == "health" { "tab active" } else { "tab" };
    let health_cur = if tab == "health" { " aria-current=\"page\"" } else { "" };
    let health_dot = match health.map(|h| h.status) {
        Some(mokkabarista_core::health::HealthLevel::Ok) => "<span class=\"h-dot h-ok\"></span>",
        Some(mokkabarista_core::health::HealthLevel::Degraded) => "<span class=\"h-dot h-warn\"></span>",
        Some(mokkabarista_core::health::HealthLevel::Down) => "<span class=\"h-dot h-down\"></span>",
        None => "",
    };
    let health_tab = format!(
        "<a class=\"{health_cls}\" href=\"/admin?tab=health\"{health_cur}>{health_dot}{health_tab_label}</a>"
    );
    let tabs = format!(
        "<nav class=\"tabs\">{}{}{}{}{}{}</nav>",
        tab_link("users", a.tab_users, users.len()),
        tab_link("groups", a.tab_groups, overview.groups.len()),
        tab_link("spaces", a.tab_spaces, overview.spaces.len()),
        tab_link("apps", "Apps", overview.apps.len()),
        tab_link("mcp", "MCP-Audit", mcp_audit.len()),
        health_tab,
    );

    let content = match tab {
        "health" => render_health_tab(lang, health),
        "groups" => {
            let mut cards = String::new();
            for g in &overview.groups {
                let gid = urlencoding::encode(&g.id);
                let name = html_escape(&g.name);
                let mut chips = String::new();
                for mid in &g.members {
                    let (avatar, raw_name) = match user_by_id(mid) {
                        Some(u) => (admin_avatar(u), shown_name(&u.user)),
                        None => (format!("<span class=\"chip-ic\">{USER_ICON_SVG}</span>"), mid.as_str()),
                    };
                    let label = html_escape(raw_name);
                    let remove = html_escape(&a.remove_member.replace("{name}", raw_name));
                    chips.push_str(&format!(
                        "<span class=\"chip has-x\">{avatar}<span class=\"chip-name\">{label}</span>\
                           <form method=\"post\" action=\"/admin/groups/{gid}/members/remove\">\
                             <input type=\"hidden\" name=\"user_id\" value=\"{}\"/>\
                             <button type=\"submit\" class=\"chip-x\" title=\"{remove}\" aria-label=\"{remove}\">&times;</button>\
                           </form></span>",
                        html_escape(mid)
                    ));
                }
                if chips.is_empty() {
                    chips = format!("<span class=\"hint\">{}</span>", a.no_members);
                }
                let count = if g.members.len() == 1 {
                    a.members_one.to_string()
                } else {
                    a.members_n.replace("{n}", &g.members.len().to_string())
                };
                let mut app_rows = String::new();
                for app in &overview.apps {
                    let app_id_enc = urlencoding::encode(&app.id);
                    let app_label = match app.id.as_str() {
                        "drive" => match lang { Lang::De => "Dateien", Lang::En => "Files" },
                        "tasks" => match lang { Lang::De => "Aufgaben", Lang::En => "Tasks" },
                        "notes" => match lang { Lang::De => "Notizen", Lang::En => "Notes" },
                        _ => app.name.as_str(),
                    };
                    let enabled = app.always_enabled || !g.disabled_apps.iter().any(|d| d == &app.id);
                    let ic = app_icon_svg(&app.icon);
                    if app.always_enabled {
                        let always_hint = match lang {
                            Lang::De => "Immer aktiv",
                            Lang::En => "Always active",
                        };
                        app_rows.push_str(&format!(
                            "<div class=\"group-app-row\">\
                               <span class=\"group-app-label\">{ic}<span>{}</span></span>\
                               <span class=\"hint\">{always_hint}</span>\
                             </div>",
                            html_escape(app_label)
                        ));
                    } else {
                        let next_val = if enabled { "false" } else { "true" };
                        let btn_label = match (lang, enabled) {
                            (Lang::De, true) => "Aktiv",
                            (Lang::De, false) => "Deaktiviert",
                            (Lang::En, true) => "Active",
                            (Lang::En, false) => "Disabled",
                        };
                        let btn_cls = if enabled { "btn-outline btn-sm" } else { "btn-sm" };
                        app_rows.push_str(&format!(
                            "<div class=\"group-app-row\">\
                               <span class=\"group-app-label\">{ic}<span>{}</span></span>\
                               <form method=\"post\" action=\"/admin/groups/{gid}/apps/{app_id_enc}\">\
                                 <input type=\"hidden\" name=\"enabled\" value=\"{next_val}\"/>\
                                 <button type=\"submit\" class=\"{btn_cls}\">{btn_label}</button>\
                               </form>\
                             </div>",
                            html_escape(app_label)
                        ));
                    }
                }
                // MCP capability toggle for this group (Opt-out, same mechanism as Spec 002)
                let mcp_enabled = !g.disabled_apps.iter().any(|d| d == "mcp");
                let mcp_next = if mcp_enabled { "false" } else { "true" };
                let mcp_label = match lang {
                    Lang::De => "MCP-Zugang (AI Agents)",
                    Lang::En => "MCP access (AI Agents)",
                };
                let mcp_btn = match (lang, mcp_enabled) {
                    (Lang::De, true) => "Aktiv",
                    (Lang::De, false) => "Deaktiviert",
                    (Lang::En, true) => "Active",
                    (Lang::En, false) => "Disabled",
                };
                let mcp_cls = if mcp_enabled { "btn-outline btn-sm" } else { "btn-sm" };
                app_rows.push_str(&format!(
                    "<div class=\"group-app-row\">\
                       <span class=\"group-app-label\">{CODE_ICON_SVG}<span>{mcp_label}</span></span>\
                       <form method=\"post\" action=\"/admin/groups/{gid}/apps/mcp\">\
                         <input type=\"hidden\" name=\"enabled\" value=\"{mcp_next}\"/>\
                         <button type=\"submit\" class=\"{mcp_cls}\">{mcp_btn}</button>\
                       </form>\
                     </div>"
                ));
                let group_apps_html = if app_rows.is_empty() {
                    String::new()
                } else {
                    format!("<div class=\"group-apps\"><div class=\"group-apps-title\">Apps</div>{app_rows}</div>")
                };
                cards.push_str(&format!(
                    "<div class=\"admin-card\" data-members=\"{members}\">\
                       <div class=\"admin-card-head\"><span class=\"icon-tile\">{USERS_ICON_SVG}</span>\
                         <div class=\"user-text\"><div class=\"title\">{name}</div><div class=\"user-sub\">{count}</div></div>\
                         <div class=\"menu-wrap\"><button type=\"button\" class=\"icon-btn\" onclick=\"toggleCtxMenu(event,this)\" aria-haspopup=\"true\" aria-label=\"{actions}\" title=\"{actions}\">{MORE_ICON_SVG}</button>\
                           <div class=\"dropdown-menu ctx-menu\" role=\"menu\">\
                             <button type=\"button\" class=\"menu-item\" role=\"menuitem\" data-action=\"/admin/groups/{gid}/rename\" data-name=\"{name}\" onclick=\"adminRenameGroup(this)\">{EDIT_ICON_SVG}<span>{rename}</span></button>\
                             <div class=\"menu-sep\"></div>\
                             <button type=\"button\" class=\"menu-item danger\" role=\"menuitem\" data-action=\"/admin/groups/{gid}/delete\" data-title=\"{dtitle}\" data-desc=\"{ddesc}\" data-btn=\"{dbtn}\" onclick=\"adminConfirm(this)\">{DELETE_ICON_SVG}<span>{delete}</span></button>\
                           </div></div></div>\
                       <div class=\"chips\">{chips}</div>\
                       {group_apps_html}\
                       <div class=\"card-foot\"><button type=\"button\" class=\"btn-outline btn-sm\" data-action=\"/admin/groups/{gid}/members\" data-desc=\"{adesc}\" onclick=\"adminAddMember(this)\">{PLUS_ICON_SVG}{add}</button></div>\
                     </div>",
                    members = html_escape(&g.members.join(" ")),
                    actions = a.actions,
                    rename = a.rename,
                    delete = a.delete,
                    dtitle = a.delete_group_title,
                    ddesc = html_escape(&a.delete_group_desc.replace("{name}", &g.name)),
                    dbtn = a.delete_group_btn,
                    adesc = html_escape(&a.add_member_desc.replace("{name}", &g.name)),
                    add = a.add_member,
                ));
            }
            let body = if overview.groups.is_empty() {
                format!(
                    "<div class=\"empty-state\"><span class=\"icon-tile\">{USERS_ICON_SVG}</span><h3>{}</h3><p>{}</p>\
                       <button type=\"button\" class=\"btn-primary\" onclick=\"openModal('m-group')\">{PLUS_ICON_SVG}{}</button></div>",
                    a.groups_empty_title, a.groups_empty_desc, a.new_group
                )
            } else {
                format!(
                    "<div class=\"admin-toolbar\"><button type=\"button\" class=\"btn-primary\" onclick=\"openModal('m-group')\">{PLUS_ICON_SVG}{}</button></div>\
                     <div class=\"card-grid\">{cards}</div>",
                    a.new_group
                )
            };
            let mut picker = String::new();
            for u in users {
                let search = html_escape(&format!("{} {} {}", u.user.display_name, u.user.username, u.user.email).to_lowercase());
                picker.push_str(&format!(
                    "<button type=\"submit\" name=\"user_id\" value=\"{id}\" class=\"picker-item\" data-id=\"{id}\" data-search=\"{search}\">{avatar}\
                       <span class=\"user-text\"><span class=\"user-name\"><span class=\"nm\">{name}</span></span><span class=\"user-sub\">@{username}</span></span>\
                       <span class=\"picker-add\">{PLUS_ICON_SVG}</span></button>",
                    id = html_escape(&u.user.id),
                    avatar = admin_avatar(u),
                    name = html_escape(shown_name(&u.user)),
                    username = html_escape(&u.user.username),
                ));
            }
            let modals = format!(
                "{}{}{}",
                modal("m-group", false, a.new_group, "m-group-desc", a.groups_empty_desc, &format!(
                    "<form method=\"post\" action=\"/admin/groups\">\
                       <div class=\"field\"><label for=\"g-name\">{}</label><input type=\"text\" id=\"g-name\" name=\"name\" placeholder=\"{}\" maxlength=\"80\" required/></div>{}</form>",
                    a.group_name, a.group_name_ph, modal_actions(a, a.create_group_btn, false, "")
                )),
                modal("m-rename", false, a.rename_title, "m-rename-desc", "", &format!(
                    "<form method=\"post\" id=\"f-rename\">\
                       <div class=\"field\"><label for=\"r-name\">{}</label><input type=\"text\" id=\"r-name\" name=\"name\" maxlength=\"80\" required/></div>{}</form>",
                    a.group_name, modal_actions(a, a.save, false, "")
                )),
                modal("m-member", false, a.add_member_title, "m-member-desc", "", &format!(
                    "<div class=\"search-input\">{SEARCH_ICON_SVG}<input type=\"search\" id=\"member-q\" placeholder=\"{}\" oninput=\"filterPicker(this.value)\" autocomplete=\"off\"/></div>\
                     <form method=\"post\" id=\"f-member\"><div class=\"picker-list\">{picker}</div></form>\
                     <p class=\"hint\" id=\"member-empty\" hidden>{}</p>\
                     <div class=\"modal-actions\"><button type=\"button\" class=\"btn-outline\" onclick=\"closeModals()\">{}</button></div>",
                    a.search_member, a.all_members, a.cancel
                )),
            );
            format!("{body}{modals}")
        }
        "spaces" => {
            let mut cards = String::new();
            for sp in &overview.spaces {
                let mut chips = String::new();
                for m in &sp.members {
                    let icon = if m.target_kind == "group" { USERS_ICON_SVG } else { USER_ICON_SVG };
                    let perm = if m.permission == "write" { a.perm_write } else { a.perm_read };
                    chips.push_str(&format!(
                        "<span class=\"chip\"><span class=\"chip-ic\">{icon}</span><span class=\"chip-name\">{}</span><span class=\"perm\">· {perm}</span></span>",
                        html_escape(&m.name)
                    ));
                }
                if chips.is_empty() {
                    chips = format!("<span class=\"hint\">{}</span>", a.owner_only);
                }
                let owner = if sp.owner_name.is_empty() { a.unknown_owner.to_string() } else { html_escape(&sp.owner_name) };
                cards.push_str(&format!(
                    "<div class=\"admin-card\">\
                       <div class=\"admin-card-head\"><span class=\"icon-tile\" style=\"background:{color};color:#fff\">{LAYERS_ICON_SVG}</span>\
                         <div class=\"user-text\"><div class=\"title\">{name}</div><div class=\"user-sub\">{owner_label}: {owner}</div></div>\
                         <a class=\"btn-outline btn-sm\" href=\"{href}\">{open}</a></div>\
                       <div class=\"chips\">{chips}</div>\
                       <div class=\"card-foot\"><span>{size_label}: {size}</span><span>{created_label}: {created}</span></div>\
                     </div>",
                    color = css_color(&sp.space.color),
                    name = html_escape(&sp.space.name),
                    owner_label = a.owner,
                    href = html_escape(&browse_href(&sp.space.root_path)),
                    open = a.open,
                    size_label = a.col_storage,
                    size = format_size(sp.storage_bytes),
                    created_label = a.created,
                    created = relative_time(sp.space.created_at, lang, a),
                ));
            }
            if overview.spaces.is_empty() {
                format!(
                    "<div class=\"empty-state\"><span class=\"icon-tile\">{LAYERS_ICON_SVG}</span><h3>{}</h3><p>{}</p></div>",
                    a.spaces_empty_title, a.spaces_empty_desc
                )
            } else {
                format!("<div class=\"card-grid\">{cards}</div>")
            }
        }
        "apps" => {
            let mut builtin_cards = String::new();
            let mut external_cards = String::new();
            let (lbl_builtin, lbl_ext, lbl_new, lbl_always, lbl_empty_ext, lbl_url, lbl_icon, lbl_order, lbl_edit_title, lbl_del_title, lbl_del_desc) = match lang {
                Lang::De => (
                    "Eingebaute Apps",
                    "Externe App-Links",
                    "Neuer App-Link",
                    "Immer aktiv",
                    "Noch keine externen App-Links angelegt.",
                    "URL (https://…)",
                    "Icon",
                    "Sortierung",
                    "App-Link bearbeiten",
                    "App-Link löschen",
                    "Möchtest du den App-Link \"{name}\" wirklich löschen?",
                ),
                Lang::En => (
                    "Built-in apps",
                    "External app links",
                    "New app link",
                    "Always active",
                    "No external app links configured yet.",
                    "URL (https://…)",
                    "Icon",
                    "Sort order",
                    "Edit app link",
                    "Delete app link",
                    "Delete the app link \"{name}\"?",
                ),
            };
            for app in &overview.apps {
                let ic = app_icon_svg(&app.icon);
                if app.kind == AppKind::Builtin {
                    let name = match app.id.as_str() {
                        "drive" => match lang { Lang::De => "Dateien", Lang::En => "Files" },
                        "tasks" => match lang { Lang::De => "Aufgaben", Lang::En => "Tasks" },
                        "notes" => match lang { Lang::De => "Notizen", Lang::En => "Notes" },
                        _ => app.name.as_str(),
                    };
                    let sub_suffix = if app.always_enabled {
                        format!(" · {lbl_always}")
                    } else {
                        String::new()
                    };
                    builtin_cards.push_str(&format!(
                        "<div class=\"admin-card\">\
                           <div class=\"admin-card-head\"><span class=\"icon-tile\">{ic}</span>\
                             <div class=\"user-text\"><div class=\"title\">{}</div><div class=\"user-sub\">{}{sub_suffix}</div></div>\
                           </div>\
                         </div>",
                        html_escape(name),
                        html_escape(&app.url),
                    ));
                } else {
                    let aid = urlencoding::encode(&app.id);
                    let name_esc = html_escape(&app.name);
                    let url_esc = html_escape(&app.url);
                    let icon_esc = html_escape(&app.icon);
                    let ddesc = html_escape(&lbl_del_desc.replace("{name}", &app.name));
                    external_cards.push_str(&format!(
                        "<div class=\"admin-card\">\
                           <div class=\"admin-card-head\"><span class=\"icon-tile\">{ic}</span>\
                             <div class=\"user-text\"><div class=\"title\">{name_esc}</div><div class=\"user-sub\">{url_esc}</div></div>\
                             <div class=\"menu-wrap\"><button type=\"button\" class=\"icon-btn\" onclick=\"toggleCtxMenu(event,this)\" aria-haspopup=\"true\" aria-label=\"{actions}\" title=\"{actions}\">{MORE_ICON_SVG}</button>\
                               <div class=\"dropdown-menu ctx-menu\" role=\"menu\">\
                                 <button type=\"button\" class=\"menu-item\" role=\"menuitem\" data-action=\"/admin/apps/{aid}/edit\" data-name=\"{name_esc}\" data-url=\"{url_esc}\" data-icon=\"{icon_esc}\" data-order=\"{order}\" onclick=\"adminEditApp(this)\">{EDIT_ICON_SVG}<span>{edit}</span></button>\
                                 <div class=\"menu-sep\"></div>\
                                 <button type=\"button\" class=\"menu-item danger\" role=\"menuitem\" data-action=\"/admin/apps/{aid}/delete\" data-title=\"{lbl_del_title}\" data-desc=\"{ddesc}\" data-btn=\"{del}\" onclick=\"adminConfirm(this)\">{DELETE_ICON_SVG}<span>{del}</span></button>\
                               </div></div></div>\
                         </div>",
                        actions = a.actions,
                        edit = a.edit,
                        del = a.delete,
                        order = app.sort_order,
                    ));
                }
            }
            let ext_section = if external_cards.is_empty() {
                format!("<p class=\"hint\">{lbl_empty_ext}</p>")
            } else {
                format!("<div class=\"card-grid\">{external_cards}</div>")
            };
            let icon_options = "<option value=\"globe\">Globe</option>\
                <option value=\"notes\">Notes</option>\
                <option value=\"tasks\">Tasks</option>\
                <option value=\"code\">Code</option>\
                <option value=\"calendar\">Calendar</option>\
                <option value=\"mail\">Mail</option>\
                <option value=\"chat\">Chat</option>\
                <option value=\"folder\">Folder</option>";
            let create_modal = modal("m-app-new", false, lbl_new, "m-app-new-desc", "", &format!(
                "<form method=\"post\" action=\"/admin/apps\">\
                   <div class=\"field\"><label for=\"app-name\">Name</label><input type=\"text\" id=\"app-name\" name=\"name\" maxlength=\"80\" required/></div>\
                   <div class=\"field\"><label for=\"app-url\">{lbl_url}</label><input type=\"url\" id=\"app-url\" name=\"url\" placeholder=\"https://\" required/></div>\
                   <div class=\"field\"><label for=\"app-icon\">{lbl_icon}</label><select id=\"app-icon\" name=\"icon\">{icon_options}</select></div>\
                   <div class=\"field\"><label for=\"app-order\">{lbl_order}</label><input type=\"number\" id=\"app-order\" name=\"sort_order\" value=\"100\"/></div>\
                   {}\
                 </form>",
                modal_actions(a, a.save, false, "")
            ));
            let edit_modal = modal("m-app-edit", false, lbl_edit_title, "m-app-edit-desc", "", &format!(
                "<form method=\"post\" id=\"f-app-edit\">\
                   <div class=\"field\"><label for=\"ae-name\">Name</label><input type=\"text\" id=\"ae-name\" name=\"name\" maxlength=\"80\" required/></div>\
                   <div class=\"field\"><label for=\"ae-url\">{lbl_url}</label><input type=\"url\" id=\"ae-url\" name=\"url\" required/></div>\
                   <div class=\"field\"><label for=\"ae-icon\">{lbl_icon}</label><select id=\"ae-icon\" name=\"icon\">{icon_options}</select></div>\
                   <div class=\"field\"><label for=\"ae-order\">{lbl_order}</label><input type=\"number\" id=\"ae-order\" name=\"sort_order\" value=\"100\"/></div>\
                   {}\
                 </form>",
                modal_actions(a, a.save, false, "")
            ));
            format!(
                "<h3 style=\"margin:.4rem 0 .6rem\">{lbl_builtin}</h3>\
                 <div class=\"card-grid\">{builtin_cards}</div>\
                 <div class=\"admin-toolbar\" style=\"margin-top:1.25rem\">\
                   <h3 style=\"margin:0;flex:1\">{lbl_ext}</h3>\
                   <button type=\"button\" class=\"btn-primary\" onclick=\"openModal('m-app-new')\">{PLUS_ICON_SVG}{lbl_new}</button>\
                 </div>\
                 {ext_section}{create_modal}{edit_modal}"
            )
        }
        "mcp" => {
            let (h_time, h_user, h_tok, h_tool, h_target, h_status, h_dur, l_empty) = match lang {
                Lang::De => ("Zeit", "Benutzer", "Token", "Tool", "Ziel", "Ergebnis", "Dauer", "Noch keine MCP-Aufrufe protokolliert."),
                Lang::En => ("Time", "User", "Token", "Tool", "Target", "Result", "Duration", "No MCP tool calls logged yet."),
            };
            if mcp_audit.is_empty() {
                format!("<p class=\"hint\">{l_empty}</p>")
            } else {
                let mut rows = String::new();
                for e in mcp_audit {
                    let st = if e.ok {
                        "<span class=\"chip\">OK</span>".to_string()
                    } else {
                        format!(
                            "<span class=\"chip\" style=\"color:var(--neg,#dc2626)\">ERR: {}</span>",
                            html_escape(e.error_summary.as_deref().unwrap_or("error"))
                        )
                    };
                    rows.push_str(&format!(
                        "<tr><td>{}</td><td>@{}</td><td>{}</td><td><code>{}</code></td><td>{}</td><td>{st}</td><td>{} ms</td></tr>",
                        format_mtime(e.created_at, lang),
                        html_escape(&e.username),
                        html_escape(&e.token_name),
                        html_escape(&e.tool_name),
                        html_escape(&e.target),
                        e.duration_ms
                    ));
                }
                format!(
                    "<div class=\"table-wrap\"><table class=\"admin-table\">\
                       <thead><tr><th>{h_time}</th><th>{h_user}</th><th>{h_tok}</th><th>{h_tool}</th><th>{h_target}</th><th>{h_status}</th><th>{h_dur}</th></tr></thead>\
                       <tbody>{rows}</tbody>\
                     </table></div>"
                )
            }
        }
        _ => {
            let mut rows = String::new();
            for u in users {
                let acc = &u.user;
                let id = urlencoding::encode(&acc.id);
                let is_me = acc.id == me.user_id;
                let is_admin = acc.role.as_str() == "admin";
                let lock = if is_me {
                    Some(("self", a.self_locked))
                } else if is_admin && acc.active && active_admins <= 1 {
                    Some(("last", a.last_admin_locked))
                } else {
                    None
                };
                let dis = if lock.is_some() { " disabled" } else { "" };
                let name = html_escape(shown_name(acc));
                let you = if is_me { format!("<span class=\"badge badge-accent\">{}</span>", a.you) } else { String::new() };
                let email = if acc.email.trim().is_empty() { String::new() } else { format!(" · {}", html_escape(&acc.email)) };
                let role_badge = if is_admin {
                    format!("<span class=\"badge badge-accent\">{}</span>", a.role_admin)
                } else {
                    format!("<span class=\"badge\">{}</span>", a.role_user)
                };
                let status_html = if acc.active {
                    format!("<span class=\"status-dot on\">{}</span>", a.status_active)
                } else {
                    format!("<span class=\"status-dot\">{}</span>", a.status_disabled)
                };
                let (toggle_val, toggle_label) = if acc.active { ("false", a.disable) } else { ("true", a.enable) };
                let note = lock
                    .map(|(_, text)| format!("<div class=\"menu-sep\"></div><div class=\"menu-note\">{LOCK_ICON_SVG}<span>{text}</span></div>"))
                    .unwrap_or_default();
                rows.push_str(&format!(
                    "<div class=\"user-row{off}\" data-id=\"{rid}\" data-username=\"{username}\" data-name=\"{name_attr}\" data-email=\"{email_attr}\" \
                       data-role=\"{role}\" data-active=\"{active}\" data-lang=\"{lang_code}\" data-lock=\"{lock_kind}\" data-lock-text=\"{lock_text}\" data-search=\"{search}\">\
                       <div class=\"c-ident user-ident\">{avatar}<div class=\"user-text\">\
                         <div class=\"user-name\"><span class=\"nm\">{name}</span>{you}</div>\
                         <div class=\"user-sub\">@{username}{email}</div></div></div>\
                       <div class=\"c-role badges\">{role_badge}{status_html}<span class=\"lang-code\">{lang_up}</span></div>\
                       <div class=\"c-seen cell-muted\"><span class=\"cell-label\">{seen_label}:</span>{seen}</div>\
                       <div class=\"c-store cell-muted\"><span class=\"cell-label\">{store_label}:</span>{store}</div>\
                       <div class=\"c-menu\"><div class=\"menu-wrap\">\
                         <button type=\"button\" class=\"icon-btn\" onclick=\"toggleCtxMenu(event,this)\" aria-haspopup=\"true\" aria-label=\"{actions}\" title=\"{actions}\">{MORE_ICON_SVG}</button>\
                         <div class=\"dropdown-menu ctx-menu\" role=\"menu\">\
                           <button type=\"button\" class=\"menu-item\" role=\"menuitem\" onclick=\"adminEditUser(this)\">{EDIT_ICON_SVG}<span>{edit}</span></button>\
                           <button type=\"button\" class=\"menu-item\" role=\"menuitem\" onclick=\"adminResetPw(this)\">{KEY_ICON_SVG}<span>{reset}</span></button>\
                           <form method=\"post\" action=\"/admin/users/{id}/active\"><input type=\"hidden\" name=\"active\" value=\"{toggle_val}\"/>\
                             <button type=\"submit\" class=\"menu-item\" role=\"menuitem\"{dis}>{POWER_ICON_SVG}<span>{toggle_label}</span></button></form>\
                           <div class=\"menu-sep\"></div>\
                           <button type=\"button\" class=\"menu-item danger\" role=\"menuitem\"{dis} data-action=\"/admin/users/{id}/delete\" data-title=\"{dtitle}\" data-desc=\"{ddesc}\" data-btn=\"{dbtn}\" onclick=\"adminConfirm(this)\">{DELETE_ICON_SVG}<span>{delete}</span></button>\
                           {note}\
                         </div></div></div>\
                     </div>",
                    off = if acc.active { "" } else { " is-off" },
                    rid = html_escape(&acc.id),
                    username = html_escape(&acc.username),
                    name_attr = html_escape(&acc.display_name),
                    email_attr = html_escape(&acc.email),
                    role = acc.role.as_str(),
                    active = acc.active,
                    lang_code = html_escape(&acc.lang),
                    lock_kind = lock.map(|l| l.0).unwrap_or(""),
                    lock_text = lock.map(|l| l.1).unwrap_or(""),
                    search = html_escape(&format!("{} {} {}", acc.display_name, acc.username, acc.email).to_lowercase()),
                    avatar = admin_avatar(u),
                    lang_up = html_escape(&acc.lang.to_uppercase()),
                    seen_label = a.col_last_seen,
                    seen = relative_time(u.last_seen_at, lang, a),
                    store_label = a.col_storage,
                    store = format_size(u.storage_bytes),
                    actions = a.actions,
                    edit = a.edit,
                    reset = a.reset_pw,
                    delete = a.delete,
                    dtitle = a.delete_title,
                    ddesc = html_escape(&a.delete_desc.replace("{name}", shown_name(acc))),
                    dbtn = a.delete_btn,
                ));
            }
            let list = format!(
                "<div class=\"admin-toolbar\">\
                   <div class=\"search-input\">{SEARCH_ICON_SVG}<input type=\"search\" placeholder=\"{}\" aria-label=\"{}\" oninput=\"filterUsers(this.value)\" autocomplete=\"off\"/></div>\
                   <button type=\"button\" class=\"btn-primary\" onclick=\"openNewUser()\">{PLUS_ICON_SVG}{}</button>\
                 </div>\
                 <div class=\"user-list\">\
                   <div class=\"user-row head\"><span>{}</span><span>{}</span><span>{}</span><span>{}</span><span></span></div>\
                   {rows}<div class=\"list-empty\" id=\"users-empty\" hidden>{}</div>\
                 </div>",
                a.search_users, a.search_users, a.new_user,
                a.col_user, a.col_role_status, a.col_last_seen, a.col_storage,
                a.no_match
            );
            let mismatch = html_escape(a.pw_mismatch);
            let modals = format!(
                "{}{}{}",
                modal("m-new", true, a.new_user, "m-new-desc", "", &format!(
                    "<form method=\"post\" action=\"/admin/users\" id=\"f-new\" data-mismatch=\"{mismatch}\">\
                       <div class=\"field\"><label for=\"n-user\">{}</label>\
                         <input type=\"text\" id=\"n-user\" name=\"username\" autocomplete=\"off\" autocapitalize=\"off\" spellcheck=\"false\" maxlength=\"64\" required/>\
                         <span class=\"hint\">{}</span></div>\
                       <div class=\"field-row\">\
                         <div class=\"field\"><label for=\"n-name\">{} <span class=\"opt\">({})</span></label><input type=\"text\" id=\"n-name\" name=\"display_name\" maxlength=\"80\"/></div>\
                         <div class=\"field\"><label for=\"n-email\">{} <span class=\"opt\">({})</span></label><input type=\"email\" id=\"n-email\" name=\"email\"/></div>\
                       </div>\
                       {}\
                       <div class=\"field\"><span class=\"field-label\">{}</span>{}</div>\
                       <div class=\"field\"><span class=\"field-label\">{}</span>{}</div>\
                       {}</form>",
                    a.f_username, a.f_username_hint,
                    a.f_display, a.optional, a.f_email, a.optional,
                    admin_pw_fields("n", a),
                    a.f_role, role_choices("role", a, "user"),
                    a.f_lang, lang_choices(&me.lang),
                    modal_actions(a, a.create_user_btn, false, ""),
                )),
                modal("m-edit", true, a.edit_title, "m-edit-desc", "", &format!(
                    "<form method=\"post\" id=\"f-edit\">\
                       <div class=\"field-row\">\
                         <div class=\"field\"><label for=\"e-name\">{}</label><input type=\"text\" id=\"e-name\" name=\"display_name\" maxlength=\"80\" required/></div>\
                         <div class=\"field\"><label for=\"e-email\">{}</label><input type=\"email\" id=\"e-email\" name=\"email\" required/></div>\
                       </div>\
                       <div class=\"field\"><span class=\"field-label\">{}</span>{}</div>\
                       <div class=\"field\"><span class=\"field-label\">{}</span>{}</div>\
                       <label class=\"switch-row\" for=\"e-active\"><span class=\"choice-text\"><span class=\"field-label\">{}</span><span class=\"hint\">{}</span></span>\
                         <input type=\"checkbox\" class=\"switch\" id=\"e-active\" onchange=\"document.getElementById('e-active-val').value=this.checked?'true':'false'\"/></label>\
                       <input type=\"hidden\" name=\"active\" id=\"e-active-val\" value=\"true\"/>\
                       <div class=\"locked-note\" id=\"e-lock\" hidden>{LOCK_ICON_SVG}<span></span></div>\
                       {}</form>",
                    a.f_display, a.f_email,
                    a.f_role, role_choices("role", a, ""),
                    a.f_lang, lang_choices(""),
                    a.f_active, a.f_active_hint,
                    modal_actions(a, a.save, false, ""),
                )),
                modal("m-pw", false, a.pw_title, "m-pw-desc", "", &format!(
                    "<form method=\"post\" id=\"f-pw\" data-mismatch=\"{mismatch}\" data-tpl=\"{}\">{}{}</form>",
                    html_escape(a.pw_desc),
                    admin_pw_fields("r", a),
                    modal_actions(a, a.pw_btn, false, ""),
                )),
            );
            format!("{list}{modals}")
        }
    };

    let confirm = modal("m-confirm", false, "", "m-confirm-desc", "", &format!(
        "<form method=\"post\" id=\"f-confirm\">{}</form>",
        modal_actions(a, "", true, "m-confirm-btn")
    ));
    let body = format!(
        "<div class=\"page-wrap admin-page\">\
           <div class=\"page-head\"><h1>{}</h1><p class=\"muted\">{}</p></div>\
           {}{stats}{tabs}{content}{confirm}\
         </div><script>{ADMIN_JS}</script>",
        a.title,
        a.subtitle,
        status_alert(lang, status),
    );
    shell_page(a.title, Some(me), spaces, lang, "admin", &body)
}

fn fmt_uptime_short(secs: u64) -> String {
    let days = secs / 86_400;
    let hours = (secs % 86_400) / 3600;
    let mins = (secs % 3600) / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {mins}m")
    } else {
        format!("{mins}m {}s", secs % 60)
    }
}

fn render_health_tab(
    lang: Lang,
    health: Option<&mokkabarista_core::health::SystemHealthReport>,
) -> String {
    use mokkabarista_core::health::HealthLevel;
    let de = lang == Lang::De;
    let css = "<style>\
      .h-dot{display:inline-block;width:8px;height:8px;border-radius:50%;margin-right:6px;vertical-align:middle}\
      .h-ok{background:#16a34a}.h-warn{background:#d97706}.h-down{background:#dc2626}\
      .h-banner{display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap;padding:16px 20px;border-radius:12px;border:1px solid var(--border);background:var(--surface);box-shadow:var(--card-shadow);margin-bottom:16px}\
      .h-badge{display:inline-flex;align-items:center;gap:6px;padding:4px 10px;border-radius:999px;font-weight:600;font-size:.82rem}\
      .h-badge.ok{background:rgba(22,163,74,.14);color:#15803d}\
      .h-badge.warn{background:rgba(217,119,6,.16);color:#b45309}\
      .h-badge.down{background:rgba(220,38,38,.15);color:#b91c1c}\
      .h-sec{background:var(--surface);border:1px solid var(--border);border-radius:12px;padding:18px 20px;margin-bottom:16px;box-shadow:var(--card-shadow)}\
      .h-sec-head{display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap;margin-bottom:12px}\
      .h-sec-head h3{margin:0;font-size:1rem}\
      .h-grid{display:grid;grid-template-columns:repeat(auto-fill,minmax(210px,1fr));gap:10px}\
      .h-tile{background:var(--surface-2);border:1px solid var(--border);border-radius:10px;padding:12px 14px}\
      .h-tile-top{display:flex;align-items:center;justify-content:space-between;gap:8px;margin-bottom:4px;font-weight:600}\
      .h-tile-meta{font-size:.82rem;opacity:.78}\
      .h-kv{display:grid;grid-template-columns:repeat(auto-fill,minmax(170px,1fr));gap:10px;margin-bottom:12px}\
      .h-kv .k{font-size:.78rem;opacity:.72}.h-kv .v{font-size:1.15rem;font-weight:600}\
      .h-bar{height:10px;border-radius:999px;background:var(--surface-2);border:1px solid var(--border);overflow:hidden;margin:8px 0 12px}\
      .h-bar>span{display:block;height:100%;border-radius:999px;background:#16a34a}\
      .h-bar.warn>span{background:#d97706}.h-bar.down>span{background:#dc2626}\
      .h-actions{display:flex;gap:8px;flex-wrap:wrap}\
      .h-pills{display:flex;gap:6px;flex-wrap:wrap;margin-bottom:12px}\
      .h-pill{font-size:.78rem;padding:2px 9px;border-radius:999px;border:1px solid var(--border);background:var(--surface-2)}\
      .h-pill.on{border-color:rgba(22,163,74,.45);color:#15803d}\
      .h-warn-list{list-style:none;padding:0;margin:0;display:flex;flex-direction:column;gap:8px}\
      .h-warn-list li{padding:10px 12px;border-radius:8px;background:rgba(217,119,6,.10);border:1px solid rgba(217,119,6,.3);font-size:.88rem}\
      .h-tbl{width:100%;border-collapse:collapse;font-size:.84rem;margin-top:8px}\
      .h-tbl th,.h-tbl td{text-align:left;padding:6px 8px;border-bottom:1px solid var(--border);word-break:break-word}\
    </style>";

    let Some(r) = health else {
        let msg = if de {
            "Systemzustand konnte nicht von boiler abgerufen werden."
        } else {
            "Could not fetch system health from boiler."
        };
        let refresh = if de { "Erneut versuchen" } else { "Retry" };
        return format!(
            "{css}<div class=\"h-sec\"><p>{msg}</p><a class=\"btn-outline btn-sm\" href=\"/admin?tab=health\">{refresh}</a></div>"
        );
    };

    let lvl_badge = |lvl: HealthLevel| -> String {
        let (cls, dot, txt) = match lvl {
            HealthLevel::Ok => ("ok", "h-ok", if de { "OK" } else { "OK" }),
            HealthLevel::Degraded => ("warn", "h-warn", if de { "Eingeschränkt" } else { "Degraded" }),
            HealthLevel::Down => ("down", "h-down", if de { "Störung" } else { "Down" }),
        };
        format!("<span class=\"h-badge {cls}\"><span class=\"h-dot {dot}\"></span>{txt}</span>")
    };

    let refresh_lbl = if de { "Aktualisieren" } else { "Refresh" };
    let banner = format!(
        "<div class=\"h-banner\">\
           <div style=\"display:flex;align-items:center;gap:12px;flex-wrap:wrap\">\
             {}\
             <strong>Mokka Barista v{}</strong>\
             <span class=\"muted\" style=\"font-size:.84rem\">{} {}</span>\
           </div>\
           <a class=\"btn-outline btn-sm\" href=\"/admin?tab=health\">{refresh_lbl}</a>\
         </div>",
        lvl_badge(r.status),
        html_escape(&r.version),
        if de { "Geprüft:" } else { "Checked:" },
        format_mtime(r.checked_at, lang),
    );

    // 1. Services
    let mut svc_tiles = String::new();
    for s in &r.services {
        let lat = s
            .latency_ms
            .map(|ms| format!("{ms} ms"))
            .unwrap_or_else(|| "–".to_string());
        let up = s
            .uptime_secs
            .map(fmt_uptime_short)
            .unwrap_or_else(|| "–".to_string());
        let ver = s
            .version
            .as_deref()
            .map(|v| format!("v{}", html_escape(v)))
            .unwrap_or_default();
        let detail = s
            .detail
            .as_deref()
            .map(|d| format!("<div class=\"h-tile-meta\" style=\"margin-top:4px\">{}</div>", html_escape(d)))
            .unwrap_or_default();
        svc_tiles.push_str(&format!(
            "<div class=\"h-tile\">\
               <div class=\"h-tile-top\"><span>{}</span>{}</div>\
               <div class=\"h-tile-meta\">{}: {lat} · {}: {up} {ver}</div>\
               {detail}\
             </div>",
            html_escape(&s.name),
            lvl_badge(s.status),
            if de { "Latenz" } else { "Latency" },
            if de { "Laufzeit" } else { "Uptime" },
        ));
    }
    let services_sec = format!(
        "<div class=\"h-sec\"><div class=\"h-sec-head\"><h3>{}</h3></div><div class=\"h-grid\">{svc_tiles}</div></div>",
        if de { "Services & Erreichbarkeit" } else { "Services & Reachability" },
    );

    // 2. Indexing & OCR
    let indexing_sec = if let Some(ref idx) = r.indexing {
        let pill = |name: &str, on: bool| {
            let cls = if on { "h-pill on" } else { "h-pill" };
            let st = if on { if de { "an" } else { "on" } } else { if de { "aus" } else { "off" } };
            format!("<span class=\"{cls}\">{name}: {st}</span>")
        };
        let ocr_lbl = match &idx.ocr_languages {
            Some(langs) if idx.extractors.ocr => format!("OCR ({})", html_escape(langs)),
            _ => "OCR".to_string(),
        };
        let failures_html = if idx.recent_failures.is_empty() {
            String::new()
        } else {
            let mut rows = String::new();
            for f in &idx.recent_failures {
                rows.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    html_escape(&f.path),
                    html_escape(&f.error),
                    f.attempts,
                    format_mtime(f.updated_at, lang),
                ));
            }
            format!(
                "<details style=\"margin-top:10px\"><summary style=\"cursor:pointer;font-weight:500\">{} ({})</summary>\
                   <table class=\"h-tbl\"><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead>\
                   <tbody>{rows}</tbody></table></details>",
                if de { "Letzte fehlgeschlagene Index-Jobs" } else { "Recent failed indexing jobs" },
                idx.recent_failures.len(),
                if de { "Pfad" } else { "Path" },
                if de { "Fehler" } else { "Error" },
                if de { "Versuche" } else { "Attempts" },
                if de { "Zeitpunkt" } else { "Time" },
            )
        };
        let retry_btn = if idx.failed > 0 {
            format!(
                "<form method=\"post\" action=\"/admin/health/retry-index\" style=\"margin:0\">\
                   <button type=\"submit\" class=\"btn-outline btn-sm\">{}</button></form>",
                if de { "Fehlgeschlagene erneut prüfen" } else { "Retry failed jobs" }
            )
        } else {
            String::new()
        };
        let rebuild_title = if de { "Volltext-Index neu aufbauen?" } else { "Rebuild full-text index?" };
        let rebuild_desc = if de {
            "Alle bestehenden Einträge im Suchindex werden geleert und sämtliche Dateien im Hintergrund neu indexiert."
        } else {
            "All existing search index entries will be cleared and every file will be re-indexed in the background."
        };
        let rebuild_btn_lbl = if de { "Index neu aufbauen" } else { "Rebuild index" };
        format!(
            "<div class=\"h-sec\">\
               <div class=\"h-sec-head\"><h3>{}</h3>\
                 <div class=\"h-actions\">{retry_btn}\
                   <button type=\"button\" class=\"btn-outline btn-sm\" data-action=\"/admin/health/rebuild-index\" data-title=\"{rebuild_title}\" data-desc=\"{rebuild_desc}\" data-btn=\"{rebuild_btn_lbl}\" onclick=\"adminConfirm(this)\">{rebuild_btn_lbl}</button>\
                 </div></div>\
               <div class=\"h-kv\">\
                 <div><div class=\"k\">{}</div><div class=\"v\">{}</div></div>\
                 <div><div class=\"k\">{}</div><div class=\"v\">{} <span class=\"muted\" style=\"font-size:.82rem;font-weight:400\">({}: {}, Backoff: {})</span></div></div>\
                 <div><div class=\"k\">{}</div><div class=\"v\">{}</div></div>\
                 <div><div class=\"k\">Worker / DB</div><div class=\"v\">{} · {}</div></div>\
               </div>\
               <div class=\"h-pills\">{}{}{}{}</div>\
               {failures_html}\
             </div>",
            if de { "Volltext-Indexierung & OCR (cupping)" } else { "Full-text Indexing & OCR (cupping)" },
            if de { "Indexiert" } else { "Indexed" },
            idx.indexed,
            if de { "Warteschlange" } else { "Queued" },
            idx.queued,
            if de { "fällig" } else { "due" },
            idx.queued_due,
            idx.queued_backoff,
            if de { "Fehlgeschlagen" } else { "Failed" },
            idx.failed,
            idx.workers,
            format_size(idx.db_size_bytes),
            pill("Text", idx.extractors.text),
            pill("PDF", idx.extractors.pdf),
            pill("Office", idx.extractors.office),
            pill(&ocr_lbl, idx.extractors.ocr),
        )
    } else {
        format!(
            "<div class=\"h-sec\"><div class=\"h-sec-head\"><h3>{}</h3></div><p class=\"muted\">{}</p></div>",
            if de { "Volltext-Indexierung & OCR (cupping)" } else { "Full-text Indexing & OCR (cupping)" },
            if de { "cupping ist derzeit nicht erreichbar oder nicht konfiguriert." } else { "cupping is currently unreachable or not configured." },
        )
    };

    // 3. Uploads & Storage
    let bar_cls = if r.storage.disk_used_percent >= 95.0 {
        "h-bar down"
    } else if r.storage.disk_used_percent >= 85.0 {
        "h-bar warn"
    } else {
        "h-bar"
    };
    let pct = r.storage.disk_used_percent.clamp(0.0, 100.0);
    let cleanup_btn = if r.uploads.stale_tus > 0 {
        format!(
            "<form method=\"post\" action=\"/admin/health/cleanup-uploads\" style=\"margin:0\">\
               <button type=\"submit\" class=\"btn-outline btn-sm\">{}</button></form>",
            if de { "Verwaiste Uploads bereinigen" } else { "Clean up stale uploads" }
        )
    } else {
        String::new()
    };
    let storage_sec = format!(
        "<div class=\"h-sec\">\
           <div class=\"h-sec-head\"><h3>{}</h3><div class=\"h-actions\">{cleanup_btn}</div></div>\
           <div style=\"display:flex;justify-content:space-between;font-size:.86rem\">\
             <span>{}: <strong>{}</strong> / {} ({:.1}%)</span>\
             <span class=\"muted\">{}: {}</span>\
           </div>\
           <div class=\"{bar_cls}\"><span style=\"width:{pct:.1}%\"></span></div>\
           <div class=\"h-kv\">\
             <div><div class=\"k\">{}</div><div class=\"v\">{} / {}</div></div>\
             <div><div class=\"k\">{}</div><div class=\"v\">{} ({})</div></div>\
             <div><div class=\"k\">{}</div><div class=\"v\">{}</div></div>\
             <div><div class=\"k\">boiler SQLite</div><div class=\"v\">{}</div></div>\
             <div><div class=\"k\">{}</div><div class=\"v\">{} ({})</div></div>\
             <div><div class=\"k\">{} (&gt;{}h)</div><div class=\"v\">{} ({})</div></div>\
           </div>\
         </div>",
        if de { "Speicher & Uploads (boiler)" } else { "Storage & Uploads (boiler)" },
        if de { "Volume-Auslastung" } else { "Volume usage" },
        format_size(r.storage.disk_used_bytes),
        format_size(r.storage.disk_total_bytes),
        r.storage.disk_used_percent,
        if de { "Frei" } else { "Free" },
        format_size(r.storage.disk_free_bytes),
        if de { "Dateien / Ordner" } else { "Files / Folders" },
        r.storage.total_files,
        r.storage.total_dirs,
        if de { "Papierkorb" } else { "Trash" },
        r.storage.trash_files,
        format_size(r.storage.trash_bytes),
        if de { "Aktive Freigaben" } else { "Active shares" },
        r.storage.active_shares,
        format_size(r.storage.db_size_bytes),
        if de { "Aktive TUS-Uploads" } else { "Active TUS uploads" },
        r.uploads.active_tus,
        format_size(r.uploads.active_tus_bytes),
        if de { "Verwaiste TUS-Uploads" } else { "Stale TUS uploads" },
        r.uploads.stale_threshold_hours,
        r.uploads.stale_tus,
        format_size(r.uploads.stale_tus_bytes),
    );

    // 4. Thumbnails & Internal Events
    let thumb_kv = if let Some(ref th) = r.thumbnails {
        let total = th.hits + th.misses;
        let rate = if total > 0 {
            format!("{:.1}%", th.hits as f64 / total as f64 * 100.0)
        } else {
            "–".to_string()
        };
        let last_err = th
            .last_error
            .as_deref()
            .map(|e| format!("<p class=\"muted\" style=\"font-size:.82rem;margin:6px 0 0\">imagor: {}</p>", html_escape(e)))
            .unwrap_or_default();
        format!(
            "<div class=\"h-kv\">\
               <div><div class=\"k\">{}</div><div class=\"v\">{} ({})</div></div>\
               <div><div class=\"k\">Cache Hits / Misses</div><div class=\"v\">{} / {} ({rate})</div></div>\
               <div><div class=\"k\">{}</div><div class=\"v\">{}</div></div>\
               <div><div class=\"k\">{}</div><div class=\"v\">cupping: {} · ristretto: {}</div></div>\
             </div>{last_err}",
            if de { "Thumbnail-Cache" } else { "Thumbnail cache" },
            th.cache_files,
            format_size(th.cache_bytes),
            th.hits,
            th.misses,
            if de { "imagor-Fehler" } else { "imagor errors" },
            th.imagor_errors,
            if de { "Interne Event-Fehler" } else { "Internal event failures" },
            r.events.cupping_failures,
            r.events.ristretto_failures,
        )
    } else {
        format!(
            "<div class=\"h-kv\">\
               <div><div class=\"k\">{}</div><div class=\"v\">cupping: {} · ristretto: {}</div></div>\
             </div>",
            if de { "Interne Event-Fehler" } else { "Internal event failures" },
            r.events.cupping_failures,
            r.events.ristretto_failures,
        )
    };
    let thumb_sec = format!(
        "<div class=\"h-sec\"><div class=\"h-sec-head\"><h3>{}</h3></div>{thumb_kv}</div>",
        if de { "Thumbnails & Interne Events" } else { "Thumbnails & Internal Events" },
    );

    // 4b. Visual Search (optional AI)
    let visual_sec = if let Some(ref vs) = r.visual_search {
        let ready_badge = if vs.ready {
            lvl_badge(HealthLevel::Ok)
        } else {
            lvl_badge(HealthLevel::Degraded)
        };
        let rb_title = if de {
            "Bild-Embeddings neu berechnen?"
        } else {
            "Rebuild visual embeddings?"
        };
        let rb_desc = if de {
            "Alle gespeicherten Bild-Embeddings werden geleert und für sämtliche Fotos im Hintergrund neu berechnet. Der Volltext-Index bleibt erhalten."
        } else {
            "All stored visual embeddings will be cleared and recomputed for all photos in the background. The full-text index remains intact."
        };
        let rb_lbl = if de {
            "Bild-Embeddings neu berechnen"
        } else {
            "Rebuild visual embeddings"
        };
        let last_err = vs
            .last_error
            .as_deref()
            .map(|e| {
                format!(
                    "<p class=\"muted\" style=\"font-size:.82rem;margin:6px 0 0\">grader: {}</p>",
                    html_escape(e)
                )
            })
            .unwrap_or_default();
        format!(
            "<div class=\"h-sec\">\
               <div class=\"h-sec-head\"><h3>{}</h3>\
                 <div class=\"h-actions\">{ready_badge}\
                   <button type=\"button\" class=\"btn-outline btn-sm\" data-action=\"/admin/health/rebuild-visual\" data-title=\"{rb_title}\" data-desc=\"{rb_desc}\" data-btn=\"{rb_lbl}\" onclick=\"adminConfirm(this)\">{rb_lbl}</button>\
                 </div></div>\
               <div class=\"h-kv\">\
                 <div><div class=\"k\">{}</div><div class=\"v\">{} <span class=\"muted\" style=\"font-size:.82rem;font-weight:400\">({})</span></div></div>\
                 <div><div class=\"k\">{}</div><div class=\"v\">{} / {} / {}</div></div>\
                 <div><div class=\"k\">RAM (RSS)</div><div class=\"v\">{}</div></div>\
                 <div><div class=\"k\">{}</div><div class=\"v\">{} · {}</div></div>\
               </div>{last_err}</div>",
            if de { "Bildinhaltssuche (grader)" } else { "Visual Image Search (grader)" },
            if de { "Modell (Preset)" } else { "Model (Preset)" },
            html_escape(&vs.model),
            html_escape(&vs.preset),
            if de { "Eingebettet / Offen / Fehler" } else { "Embedded / Pending / Failed" },
            vs.visual_indexed,
            vs.visual_pending,
            vs.visual_failed,
            format_size(vs.rss_bytes),
            if de { "Suchanfragen / Fehler" } else { "Text queries / Errors" },
            vs.text_queries,
            vs.errors,
        )
    } else {
        String::new()
    };

    // 5. Warnings
    let warn_sec = if r.warnings.is_empty() {
        String::new()
    } else {
        let mut items = String::new();
        for w in &r.warnings {
            let text = match w.as_str() {
                "default_auth_pass" => if de {
                    "Das Admin-Konto nutzt noch das Standard-Passwort (admin) – bitte im Profil oder in der Benutzerverwaltung ändern."
                } else {
                    "The admin account still uses the default password (admin) — please change it in your profile or user management."
                },
                "default_auth_token" => if de {
                    "Standard-Service-Token (AUTH_TOKEN=dev-token) ist noch aktiv – bitte zufälliges Secret setzen."
                } else {
                    "Default service token (AUTH_TOKEN=dev-token) is still configured — please set a random secret."
                },
                "default_wopi_secret" => if de {
                    "Standard-WOPI-Secret (WOPI_SECRET=dev-wopi-secret) ist noch aktiv – bitte in .env ersetzen."
                } else {
                    "Default WOPI secret (WOPI_SECRET=dev-wopi-secret) is still configured — please replace it in .env."
                },
                "disk_critical" => if de {
                    "Kritische Speicherplatz-Auslastung (≥ 95 %) auf dem Daten-Volume!"
                } else {
                    "Critical disk usage (≥ 95%) on the data volume!"
                },
                "disk_high" => if de {
                    "Hohe Speicherplatz-Auslastung (≥ 85 %) auf dem Daten-Volume."
                } else {
                    "High disk usage (≥ 85%) on the data volume."
                },
                other => other,
            };
            items.push_str(&format!("<li>{}</li>", html_escape(text)));
        }
        format!(
            "<div class=\"h-sec\"><div class=\"h-sec-head\"><h3>{}</h3></div><ul class=\"h-warn-list\">{items}</ul></div>",
            if de { "Hinweise & Betriebssicherheit" } else { "Warnings & Operational Security" },
        )
    };

    format!("{css}{banner}{warn_sec}{services_sec}{indexing_sec}{visual_sec}{storage_sec}{thumb_sec}")
}

const ADMIN_JS: &str = r#"
function openModal(id){
  closeCtxMenus();
  var m=document.getElementById(id); if(!m) return;
  m.classList.add('open');
  var f=m.querySelector('input:not([type=hidden]):not([type=radio]):not([disabled]):not([readonly])');
  if(f) setTimeout(function(){ f.focus(); }, 30);
}
function closeModals(){
  document.querySelectorAll('.modal-backdrop.open').forEach(function(m){ m.classList.remove('open'); });
}
document.addEventListener('keydown', function(e){ if(e.key==='Escape') closeModals(); });
function rowData(btn){ return btn.closest('[data-id]').dataset; }
function setRadio(form, name, val){
  var r=form.querySelector('input[name="'+name+'"][value="'+val+'"]'); if(r) r.checked=true;
}
function resetPwFields(form){
  form.querySelectorAll('input[name=password],input[name=confirm_password]').forEach(function(i){ i.type='password'; i.setCustomValidity(''); });
  form.querySelectorAll('.pw-field .icon-btn').forEach(function(b){ b.setAttribute('aria-pressed','false'); });
}
function openNewUser(){
  var f=document.getElementById('f-new'); f.reset(); resetPwFields(f); openModal('m-new');
}
function adminEditUser(btn){
  var d=rowData(btn), f=document.getElementById('f-edit');
  f.action='/admin/users/'+encodeURIComponent(d.id)+'/update';
  document.getElementById('m-edit-desc').textContent='@'+d.username;
  f.elements['display_name'].value=d.name || d.username;
  f.elements['email'].value=d.email;
  setRadio(f,'role',d.role); setRadio(f,'lang',d.lang);
  var locked=!!d.lock;
  f.querySelectorAll('input[name=role]').forEach(function(r){ r.disabled=locked; });
  var sw=document.getElementById('e-active'), hv=document.getElementById('e-active-val');
  sw.checked=d.active==='true'; sw.disabled=locked; hv.value=d.active; hv.disabled=locked;
  var note=document.getElementById('e-lock'); note.hidden=!locked;
  note.querySelector('span').textContent=d.lockText || '';
  openModal('m-edit');
}
function adminResetPw(btn){
  var d=rowData(btn), f=document.getElementById('f-pw');
  f.action='/admin/users/'+encodeURIComponent(d.id)+'/password';
  f.reset(); resetPwFields(f);
  document.getElementById('m-pw-desc').textContent=f.dataset.tpl.replace('{name}', d.name || d.username);
  openModal('m-pw');
}
function adminConfirm(btn){
  var d=btn.dataset, f=document.getElementById('f-confirm');
  f.action=d.action;
  document.getElementById('m-confirm-title').textContent=d.title;
  document.getElementById('m-confirm-desc').textContent=d.desc;
  document.getElementById('m-confirm-btn').textContent=d.btn;
  openModal('m-confirm');
}
function adminRenameGroup(btn){
  var f=document.getElementById('f-rename');
  f.action=btn.dataset.action; f.elements['name'].value=btn.dataset.name;
  openModal('m-rename');
  setTimeout(function(){ f.elements['name'].select(); }, 40);
}
function adminEditApp(btn){
  var d=btn.dataset, f=document.getElementById('f-app-edit');
  f.action=d.action;
  f.elements['name'].value=d.name || '';
  f.elements['url'].value=d.url || '';
  f.elements['icon'].value=d.icon || 'globe';
  f.elements['sort_order'].value=d.order || '100';
  openModal('m-app-edit');
}
function adminAddMember(btn){
  var members=(btn.closest('[data-members]').dataset.members||'').split(' ');
  var f=document.getElementById('f-member'); f.action=btn.dataset.action;
  document.getElementById('m-member-desc').textContent=btn.dataset.desc;
  document.getElementById('member-q').value='';
  var any=false;
  f.querySelectorAll('.picker-item').forEach(function(it){
    var isMember=members.indexOf(it.dataset.id)>=0;
    it.dataset.member=isMember?'1':''; it.hidden=isMember; if(!isMember) any=true;
  });
  document.getElementById('member-empty').hidden=any;
  openModal('m-member');
}
function filterPicker(v){
  v=v.trim().toLowerCase();
  document.querySelectorAll('#f-member .picker-item').forEach(function(it){
    it.hidden=it.dataset.member==='1' || (v!=='' && it.dataset.search.indexOf(v)<0);
  });
}
function filterUsers(v){
  v=v.trim().toLowerCase(); var n=0;
  document.querySelectorAll('.user-row[data-search]').forEach(function(r){
    var show=v==='' || r.dataset.search.indexOf(v)>=0; r.hidden=!show; if(show) n++;
  });
  document.getElementById('users-empty').hidden=n>0;
}
function togglePw(id, btn){
  var i=document.getElementById(id); var show=i.type==='password';
  i.type=show?'text':'password'; btn.setAttribute('aria-pressed', show?'true':'false');
}
function genPw(a, b){
  var c='ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789', r=new Uint32Array(16), s='';
  crypto.getRandomValues(r);
  for(var i=0;i<r.length;i++) s+=c[r[i]%c.length];
  [a,b].forEach(function(id){ var el=document.getElementById(id); el.value=s; el.type='text'; el.setCustomValidity(''); });
  var t=document.getElementById(a).parentElement.querySelector('.icon-btn'); if(t) t.setAttribute('aria-pressed','true');
}
function checkMatch(form){
  var p=form.elements['password'], c=form.elements['confirm_password'];
  c.setCustomValidity(c.value && c.value!==p.value ? form.dataset.mismatch : '');
}
"#;

/// Full-screen office editor: Collabora fills the whole window, its own
/// close button (`UI_Close` via postMessage) returns to the folder.
pub fn render_collabora_html(me: &MeInfo, path: &str, sess: &WopiSessionResponse) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let name = path.rsplit('/').next().unwrap_or(path);
    let name_esc = html_escape(name);
    let parent = match path.trim_end_matches('/').rfind('/') {
        Some(0) | None => "/".to_string(),
        Some(i) => path[..i].to_string(),
    };
    let back_href = html_escape(&browse_href(&parent));
    let action_esc = html_escape(&sess.action_url);
    let token_esc = html_escape(&sess.access_token);
    format!(
        "<!doctype html><html lang=\"{lang_attr}\">\
        <head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
        <meta name=\"theme-color\" content=\"#0B2545\">\
        <link rel=\"icon\" href=\"/favicon.ico\" sizes=\"32x32\"/>\
        <link rel=\"icon\" type=\"image/svg+xml\" href=\"/favicon.svg\"/>\
        <title>{name_esc} — Mokka Barista</title><style>{THEME_CSS}\
        html, body {{ height: 100%; margin: 0; overflow: hidden; background: var(--background); }}\
        #collabora-frame {{ position: fixed; inset: 0; width: 100%; height: 100%; border: 0; display: block; background: var(--background); }}\
        .editor-loading {{ position: fixed; inset: 0; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 1rem; background: var(--background); color: var(--muted); z-index: 2; transition: opacity .25s; }}\
        .editor-loading.done {{ opacity: 0; pointer-events: none; }}\
        .editor-loading .brand-mark {{ width: 44px; height: 44px; }}\
        .editor-loading .file {{ color: var(--foreground); font-weight: 600; }}\
        .editor-spinner {{ width: 22px; height: 22px; border-radius: 50%; border: 2.5px solid var(--border); border-top-color: var(--accent); animation: spin .8s linear infinite; }}\
        @keyframes spin {{ to {{ transform: rotate(360deg); }} }}\
        </style>\
        <script>(function(){{var p=localStorage.getItem('mokka_theme_pref')||'auto';var d=p==='dark'||(p==='auto'&&window.matchMedia&&matchMedia('(prefers-color-scheme: dark)').matches);document.documentElement.setAttribute('data-mode',d?'dark':'light');}})();</script>\
        </head><body>\
        <div class=\"editor-loading\" id=\"editor-loading\">\
          <div class=\"brand-mark\">{LOGO_SVG}</div>\
          <div class=\"file\">{name_esc}</div>\
          <div class=\"editor-spinner\" aria-hidden=\"true\"></div>\
          <a class=\"btn-outline\" href=\"{back_href}\">&larr; {back}</a>\
        </div>\
        <form id=\"wopi-form\" method=\"post\" action=\"{action_esc}\" target=\"collabora-frame\">\
          <input type=\"hidden\" name=\"access_token\" value=\"{token_esc}\"/>\
          <input type=\"hidden\" name=\"access_token_ttl\" value=\"{ttl}\"/>\
        </form>\
        <iframe id=\"collabora-frame\" name=\"collabora-frame\" title=\"{name_esc}\" allow=\"clipboard-read *; clipboard-write *; fullscreen\" allowfullscreen></iframe>\
        <script>(function(){{\
          var form = document.getElementById('wopi-form');\
          var frame = document.getElementById('collabora-frame');\
          var loading = document.getElementById('editor-loading');\
          var backHref = {back_js};\
          var editorOrigin = new URL(form.action).origin;\
          var loaded = false;\
          frame.addEventListener('load', function(){{ if (!loaded) return; setTimeout(function(){{ loading.classList.add('done'); }}, 400); }});\
          window.addEventListener('message', function(e){{\
            if (e.origin !== editorOrigin) return;\
            var msg; try {{ msg = typeof e.data === 'string' ? JSON.parse(e.data) : e.data; }} catch (_) {{ return; }}\
            if (!msg || !msg.MessageId) return;\
            if (msg.MessageId === 'App_LoadingStatus' && msg.Values && msg.Values.Status === 'Frame_Ready') {{\
              frame.contentWindow.postMessage(JSON.stringify({{ MessageId: 'Host_PostmessageReady', SendTime: Date.now(), Values: {{}} }}), editorOrigin);\
            }}\
            if (msg.MessageId === 'App_LoadingStatus' && msg.Values && msg.Values.Status === 'Document_Loaded') loading.classList.add('done');\
            if (msg.MessageId === 'UI_Close') window.location.href = backHref;\
          }});\
          loaded = true;\
          form.submit();\
        }})();</script>\
        </body></html>",
        lang_attr = txt.html_lang,
        back = html_escape(txt.back_btn),
        ttl = sess.access_token_ttl,
        // JSON inside <script>: escape '<' so a path can't close the tag.
        back_js = serde_json::to_string(&browse_href(&parent))
            .unwrap_or_else(|_| "\"/\"".to_string())
            .replace('<', "\\u003c"),
    )
}

pub fn render_preview_html(me: &MeInfo, spaces: &[SpaceInfo], entry: &DavEntry) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let name_esc = html_escape(&entry.name);
    let path_esc = html_escape(&entry.path);
    let enc_path = urlencoding::encode(&entry.path);
    let preview_widget = if is_image_name(&entry.name) {
        format!(
            "<div style=\"text-align:center;background:var(--oc-surface-2);padding:1rem;border-radius:10px\">\
             <img src=\"/api/download?path={enc_path}\" alt=\"{name_esc}\" style=\"max-width:100%;max-height:70vh;border-radius:6px\"/></div>"
        )
    } else if entry.name.to_lowercase().ends_with(".pdf") || is_text_name(&entry.name) {
        format!("<iframe src=\"/api/download?path={enc_path}\" title=\"{name_esc}\"></iframe>")
    } else {
        format!(
            "<div class=\"inline-panel\">{FILE_ICON_SVG} <span>{name_esc}</span> \
             <a class=\"btn-primary\" href=\"/api/download?path={enc_path}\">Download</a></div>"
        )
    };
    let size_str = format_size(entry.size);
    let modified_str = format_mtime(entry.mtime, lang);
    let body = format!(
        "<div style=\"display:flex;align-items:flex-start;gap:1rem\">\
        <div style=\"flex:1;min-width:0\">\
        <div class=\"action-bar\" style=\"justify-content:space-between\">\
          <div style=\"display:flex;gap:.6rem;align-items:center\"><a class=\"chip-action\" href=\"/\">&larr; {}</a><strong>{name_esc}</strong></div>\
          <a class=\"btn-outline\" href=\"/api/download?path={enc_path}\">Download</a>\
        </div>\
        {preview_widget}\
        </div>\
        <aside id=\"details-panel\" class=\"details-panel\">\
          <div class=\"details-head\"><span>{}</span><button type=\"button\" class=\"icon-btn\" onclick=\"toggleDetails(false)\" aria-label=\"Close\">&times;</button></div>\
          <div style=\"font-weight:600;word-break:break-word\">{path_esc}</div>\
          <div class=\"meta-grid\">\
            <span class=\"meta-k\">{}</span><span class=\"meta-v\">{modified_str}</span>\
            <span class=\"meta-k\">{}</span><span class=\"meta-v\">{size_str}</span>\
            <span class=\"meta-k\">{}</span><span class=\"meta-v\">{}</span>\
            <span class=\"meta-k\">ETag</span><span class=\"meta-v\">{}</span>\
            <span class=\"meta-k\">ID</span><span class=\"meta-v\">{}</span>\
          </div>\
        </aside>\
        </div>\
        <script>(function(){{var p=document.getElementById('details-panel');if(p&&localStorage.getItem('mokka_details_open')==='1')p.classList.add('open');}})();</script>",
        txt.back_btn, txt.details_title, txt.last_modified_label, txt.col_size, txt.content_type_label,
        html_escape(&entry.content_type), html_escape(&entry.etag), html_escape(&entry.id),
    );
    shell_page(&entry.name, Some(me), spaces, lang, "files", &body)
}

pub fn render_search_html(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    query: &str,
    scope: &str,
    res: &SearchResponse,
    visual_enabled: bool,
    similar_mode: bool,
) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let q_esc = html_escape(query);
    let q_enc = urlencoding::encode(query);

    let (lbl_all, lbl_name, lbl_content, lbl_ocr, lbl_visual) = match lang {
        Lang::De => ("Alle", "Dateiname", "Inhalt", "Bildtext", "Bildinhalt"),
        Lang::En => ("All", "Filename", "Content", "Image text", "Image content"),
    };
    let chip = |s: &str, lbl: &str| {
        let active = if scope == s { " active\" aria-current=\"true" } else { "" };
        format!("<a class=\"chip-action{active}\" href=\"/?q={q_enc}&scope={s}\">{lbl}</a>")
    };
    let chips = if similar_mode {
        String::new()
    } else {
        let vis_chip = if visual_enabled {
            chip("visual", lbl_visual)
        } else {
            String::new()
        };
        format!(
            "<div class=\"search-scopes\">{}{}{}{}{}</div>",
            chip("all", lbl_all),
            chip("name", lbl_name),
            chip("content", lbl_content),
            chip("ocr", lbl_ocr),
            vis_chip,
        )
    };

    let mut rows = String::new();
    for hit in &res.hits {
        let name_esc = html_escape(&hit.name);
        let path_esc = html_escape(&hit.path);
        let mut badges = String::new();
        for m in &hit.matched_in {
            let label = match (m.as_str(), lang) {
                ("content", Lang::De) => Some("Dokument"),
                ("content", Lang::En) => Some("Document"),
                ("ocr", Lang::De) => Some("Bildtext"),
                ("ocr", Lang::En) => Some("Image text"),
                ("photo", Lang::De) => Some("Fotodaten"),
                ("photo", Lang::En) => Some("Photo info"),
                ("visual", Lang::De) => Some("Bildinhalt"),
                ("visual", Lang::En) => Some("Image content"),
                _ => None,
            };
            if let Some(l) = label {
                badges.push_str(&format!("<span class=\"match-badge\">{l}</span>"));
            }
        }
        let snip_html = hit
            .snippet
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(|s| format!("<span class=\"s-snippet\">{}</span>", render_snippet_html(s)))
            .unwrap_or_default();
        let type_ic = browser::type_icon(&hit.name, false);
        let icon_html = if is_image_name(&hit.name) {
            format!(
                "<img class=\"thumb-sm\" src=\"/api/thumbnails/{}?path={}&amp;etag=latest\" alt=\"\" loading=\"lazy\" \
                   onerror=\"this.hidden=true;this.nextElementSibling.hidden=false\"/><span class=\"ico-fallback\" hidden>{type_ic}</span>",
                urlencoding::encode(&hit.node_id),
                urlencoding::encode(&hit.path),
            )
        } else {
            type_ic
        };
        let parent = match hit.path.rfind('/') {
            Some(0) | None => "/".to_string(),
            Some(i) => hit.path[..i].to_string(),
        };
        let location = if parent == "/" {
            browser_text(lang, "personal_files").to_string()
        } else {
            format_display_path(&parent, spaces)
        };
        rows.push_str(&format!(
            "<div class=\"t-row s-row\">\
               <div class=\"t-name\"><span class=\"f-icon\">{icon_html}</span>\
                 <span class=\"f-text\">\
                   <a class=\"f-title s-title\" href=\"/preview/{}?path={}\" title=\"{path_esc}\">{name_esc}</a>\
                   <span class=\"t-sub\"><a class=\"s-loc\" href=\"{}\">{}</a>{badges}</span>{snip_html}\
                 </span></div>\
               <div class=\"t-size\">{}</div>\
             </div>",
            urlencoding::encode(&hit.node_id),
            urlencoding::encode(&hit.path),
            browse_href(&parent),
            html_escape(&location),
            format_size(hit.size)
        ));
    }
    let list = if rows.is_empty() {
        format!(
            "<div class=\"fb-empty\"><div class=\"fb-empty-icon\">{SEARCH_ICON_SVG}</div><h3>{}</h3><p>{}</p></div>",
            txt.no_results,
            match lang {
                Lang::De => "Probiere einen anderen Suchbegriff oder einen anderen Bereich.",
                Lang::En => "Try another search term or scope.",
            }
        )
    } else {
        format!(
            "<div class=\"t-list\"><div class=\"t-row s-row t-head\"><div>{}</div><div>{}</div></div>{rows}</div>",
            txt.col_name, txt.col_size
        )
    };
    let body = format!(
        "<div class=\"search-head\">\
           <a class=\"back-link\" href=\"/\">&larr; {}</a>\
           <h1>{} &ldquo;{q_esc}&rdquo;</h1>\
           <p class=\"muted\">{}</p>\
         </div>\
         {chips}\
         {list}",
        txt.back_to_browser,
        txt.search_results_for,
        match (lang, res.total) {
            (Lang::De, 1) => "1 Treffer".to_string(),
            (Lang::De, n) => format!("{n} Treffer"),
            (Lang::En, 1) => "1 result".to_string(),
            (Lang::En, n) => format!("{n} results"),
        }
    );
    shell_page(txt.search_title, Some(me), spaces, lang, "files", &body)
}

/// Escapes raw snippet text completely and converts only neutral markers `\u{1}…\u{2}` into `<mark>…</mark>`.
pub fn render_snippet_html(raw: &str) -> String {
    html_escape(raw)
        .replace('\u{1}', "<mark>")
        .replace('\u{2}', "</mark>")
}

/// Rückmeldung nach einer Aktion (`?status=<key>`); unbekannte Schlüssel werden ignoriert.
fn status_alert(lang: Lang, status: Option<&str>) -> String {
    let txt = t(lang);
    let (ok, msg) = match status.unwrap_or("") {
        "name_ok" => (true, txt.status_name_ok),
        "name_err" => (false, txt.status_name_err),
        "pw_ok" => (true, txt.status_pw_ok),
        "pw_wrong" => (false, txt.status_pw_wrong),
        "pw_mismatch" => (false, txt.status_pw_mismatch),
        "pw_short" => (false, txt.status_pw_short),
        "pw_err" => (false, txt.status_pw_err),
        "avatar_ok" => (true, txt.status_avatar_ok),
        "avatar_removed" => (true, txt.status_avatar_removed),
        "avatar_err" => (false, txt.status_avatar_err),
        other => {
            let a = admin_t(lang);
            match other {
                "user_created" => (true, a.st_user_created),
                "user_exists" => (false, a.st_user_exists),
                "invalid" => (false, a.st_invalid),
                "user_updated" => (true, a.st_user_updated),
                "user_enabled" => (true, a.st_user_enabled),
                "user_disabled" => (true, a.st_user_disabled),
                "user_deleted" => (true, a.st_user_deleted),
                "pw_reset" => (true, a.st_pw_reset),
                "self_lockout" => (false, a.st_self_lockout),
                "last_admin" => (false, a.st_last_admin),
                "group_created" => (true, a.st_group_created),
                "group_exists" => (false, a.st_group_exists),
                "group_renamed" => (true, a.st_group_renamed),
                "group_deleted" => (true, a.st_group_deleted),
                "member_added" => (true, a.st_member_added),
                "member_removed" => (true, a.st_member_removed),
                "app_created" => (true, if lang == Lang::De { "App-Link angelegt." } else { "App link created." }),
                "app_updated" => (true, if lang == Lang::De { "App-Link aktualisiert." } else { "App link updated." }),
                "app_deleted" => (true, if lang == Lang::De { "App-Link gelöscht." } else { "App link deleted." }),
                "app_invalid_url" => (false, if lang == Lang::De { "Ungültige URL (nur http:// oder https:// erlaubt)." } else { "Invalid URL (only http:// or https:// allowed)." }),
                "group_app_updated" => (true, if lang == Lang::De { "App-Freigabe für die Gruppe aktualisiert." } else { "Group app permission updated." }),
                "health_retried" => (true, if lang == Lang::De { "Fehlgeschlagene Index-Jobs wurden erneut eingereiht." } else { "Failed indexing jobs were re-queued." }),
                "health_cleaned" => (true, if lang == Lang::De { "Verwaiste TUS-Uploads wurden bereinigt." } else { "Stale TUS uploads were cleaned up." }),
                "health_rebuilding" => (true, if lang == Lang::De { "Neuaufbau des Volltext-Index wurde gestartet." } else { "Full-text index rebuild started." }),
                "health_visual_rebuilding" => (true, if lang == Lang::De { "Neuberechnung der Bild-Embeddings wurde gestartet." } else { "Visual embedding rebuild started." }),
                "health_err" => (false, if lang == Lang::De { "Wartungsaktion konnte nicht ausgeführt werden." } else { "Maintenance action failed." }),
                "admin_err" => (false, a.st_error),
                _ => return String::new(),
            }
        }
    };
    let (class, icon, role) = if ok {
        ("alert-ok", CHECK_CIRCLE_ICON_SVG, "status")
    } else {
        ("alert-err", ALERT_ICON_SVG, "alert")
    };
    // Die URL ohne ?status merken, damit ein Neuladen die Meldung nicht wiederholt
    format!(
        "<div class=\"alert {class}\" role=\"{role}\">{icon}<span>{msg}</span>\
           <button type=\"button\" class=\"icon-btn\" onclick=\"this.parentElement.remove()\" aria-label=\"Close\">&times;</button>\
         </div>\
         <script>(function(){{var u=new URL(location.href);u.searchParams.delete('status');history.replaceState(null,'',u.pathname+u.search+u.hash);}})();</script>"
    )
}

fn settings_card(title: &str, desc: &str, body: &str) -> String {
    format!(
        "<section class=\"set-card\">\
           <div class=\"set-info\"><h2>{title}</h2><p>{desc}</p></div>\
           <div class=\"set-body\">{body}</div>\
         </section>"
    )
}

fn password_field(name: &str, placeholder: &str, autocomplete: &str, minlength: bool, show_label: &str) -> String {
    let id = format!("pw-{name}");
    let min = if minlength {
        format!(" minlength=\"{}\"", crate::MIN_PASSWORD_LEN)
    } else {
        String::new()
    };
    format!(
        "<div class=\"field\"><label for=\"{id}\">{placeholder}</label>\
           <div class=\"pw-field\">\
             <input type=\"password\" id=\"{id}\" name=\"{name}\" autocomplete=\"{autocomplete}\" required{min}/>\
             <button type=\"button\" class=\"icon-btn\" onclick=\"togglePw('{id}',this)\" title=\"{show_label}\" aria-label=\"{show_label}\" aria-pressed=\"false\">{WYSIWYG_ICON_SVG}</button>\
           </div>\
         </div>"
    )
}

pub fn render_profile_html(me: &MeInfo, spaces: &[SpaceInfo], status: Option<&str>) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let disp = if me.display_name.trim().is_empty() { &me.username } else { &me.display_name };
    let initials: String = me.username.chars().take(2).collect::<String>().to_ascii_uppercase();
    let avatar_inner = if me.has_avatar {
        format!(
            "<img id=\"avatar-img\" src=\"/api/avatar/{}\" alt=\"\"/>",
            urlencoding::encode(&me.user_id)
        )
    } else {
        format!(
            "<span id=\"avatar-initials\">{}</span><img id=\"avatar-img\" alt=\"\" hidden/>",
            html_escape(&initials)
        )
    };
    let (role_label, role_class) = if me.role == "admin" {
        (txt.role_admin, "badge badge-accent")
    } else {
        (txt.role_user, "badge")
    };
    let remove_btn = if me.has_avatar {
        format!(
            "<form method=\"post\" action=\"/profile/avatar/delete\" id=\"avatar-remove-form\">\
               <button type=\"submit\" class=\"btn-outline\" style=\"color:var(--neg)\">{}</button>\
             </form>",
            txt.remove_avatar_btn
        )
    } else {
        String::new()
    };

    let hero = format!(
        "<section class=\"profile-hero\">\
           <form id=\"avatar-form\" method=\"post\" action=\"/profile/avatar\" enctype=\"multipart/form-data\" style=\"margin:0\">\
             <label class=\"avatar-xl\" title=\"{change}\">{avatar_inner}\
               <span class=\"avatar-cam\">{CAMERA_ICON_SVG}</span>\
               <input type=\"file\" id=\"avatar-input\" name=\"avatar\" accept=\"image/png,image/jpeg,image/gif,image/webp\" required hidden onchange=\"previewAvatar(this)\" aria-label=\"{change}\"/>\
             </label>\
           </form>\
           <div class=\"hero-text\">\
             <div class=\"hero-name\">{name}</div>\
             <div class=\"hero-meta\"><span class=\"muted\">@{user}</span><span class=\"{role_class}\">{role_label}</span></div>\
           </div>\
           <div class=\"hero-actions\">\
             <div class=\"row\" id=\"avatar-idle\">\
               <button type=\"button\" class=\"btn-outline\" onclick=\"document.getElementById('avatar-input').click()\">{CAMERA_ICON_SVG}{choose}</button>\
               {remove_btn}\
             </div>\
             <div class=\"row\" id=\"avatar-pending\" hidden>\
               <button type=\"button\" class=\"btn-outline\" onclick=\"location.reload()\">{cancel}</button>\
               <button type=\"submit\" form=\"avatar-form\" class=\"btn-primary\">{upload}</button>\
             </div>\
             <span class=\"hint\">{avatar_hint}</span>\
           </div>\
         </section>",
        change = txt.change_avatar_label,
        name = html_escape(disp),
        user = html_escape(&me.username),
        choose = txt.choose_avatar_btn,
        cancel = txt.cancel_btn,
        upload = txt.upload_avatar_btn,
        avatar_hint = txt.avatar_desc,
    );

    let personal = settings_card(
        txt.personal_data_title,
        txt.personal_data_desc,
        &format!(
            "<form method=\"post\" action=\"/profile/name\">\
               <div class=\"field\"><label for=\"f-username\">{}</label>\
                 <input type=\"text\" id=\"f-username\" value=\"{}\" readonly/>\
                 <span class=\"hint\">{}</span></div>\
               <div class=\"field\"><label for=\"f-display\">{}</label>\
                 <input type=\"text\" id=\"f-display\" name=\"display_name\" value=\"{}\" maxlength=\"80\" autocomplete=\"name\" required/></div>\
               <div class=\"form-actions\"><button class=\"btn-primary\" type=\"submit\">{}</button></div>\
             </form>",
            txt.username_label,
            html_escape(&me.username),
            txt.username_hint,
            txt.display_name_label,
            html_escape(disp),
            txt.save_btn,
        ),
    );

    let security = settings_card(
        txt.security_title,
        txt.security_desc,
        &format!(
            "<form method=\"post\" action=\"/profile/password\" oninput=\"checkPwMatch(this)\">\
               <input type=\"text\" name=\"username\" value=\"{}\" autocomplete=\"username\" hidden/>\
               {}{}{}\
               <div class=\"form-actions\"><button class=\"btn-primary\" type=\"submit\">{}</button></div>\
             </form>",
            html_escape(&me.username),
            password_field("current_password", txt.current_pw_placeholder, "current-password", false, txt.show_pw),
            password_field("new_password", txt.new_pw_placeholder, "new-password", true, txt.show_pw),
            password_field("confirm_password", txt.confirm_pw_placeholder, "new-password", true, txt.show_pw),
            txt.change_pw_btn,
        ),
    );

    let script = format!(
        "<script>\
         function previewAvatar(inp){{\
           var f=inp.files&&inp.files[0]; if(!f) return;\
           var img=document.getElementById('avatar-img'), ini=document.getElementById('avatar-initials');\
           img.src=URL.createObjectURL(f); img.hidden=false; if(ini) ini.hidden=true;\
           document.getElementById('avatar-idle').hidden=true;\
           document.getElementById('avatar-pending').hidden=false;\
         }}\
         function togglePw(id,btn){{\
           var i=document.getElementById(id); var show=i.type==='password';\
           i.type=show?'text':'password'; btn.setAttribute('aria-pressed',show?'true':'false');\
         }}\
         function checkPwMatch(form){{\
           var n=form.elements['new_password'], c=form.elements['confirm_password'];\
           c.setCustomValidity(c.value&&c.value!==n.value?{mismatch}:'');\
         }}\
         </script>",
        mismatch = serde_json::to_string(txt.status_pw_mismatch).unwrap_or_else(|_| "''".to_string()),
    );

    let body = format!(
        "<div class=\"page-wrap\">\
           {alert}\
           <div class=\"page-head\"><h1>{title}</h1><p class=\"muted\">{subtitle}</p></div>\
           {hero}{personal}{security}\
         </div>{script}",
        alert = status_alert(lang, status),
        title = txt.profile_title,
        subtitle = txt.profile_subtitle,
    );
    shell_page(txt.profile_title, Some(me), spaces, lang, "profile", &body)
}

pub fn render_settings_html(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    public_boiler_url: &str,
    tokens_resp: &TokensListResponse,
    created_token: Option<&CreatedApiToken>,
    mcp_audit: &[McpAuditEntry],
) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);

    let theme_choice = |value: &str, label: &str, icon: &str, preview: &str| {
        format!(
            "<button type=\"button\" class=\"choice\" data-theme-choice=\"{value}\" onclick=\"pickTheme('{value}')\" aria-pressed=\"false\">\
               {preview}\
               <span class=\"choice-label\">{icon}{label}<span class=\"choice-check\">{CHECK_ICON_SVG}</span></span>\
             </button>"
        )
    };
    // Mini-Fenster: Seitenleiste, zwei Textzeilen, Mint-Button
    const PREV: &str = "<span class=\"tp-side\"></span><span class=\"tp-main\"><span class=\"tp-bar\" style=\"width:70%\"></span><span class=\"tp-bar\" style=\"width:45%\"></span><span class=\"tp-btn\"></span></span>";
    let light_prev = format!("<span class=\"theme-prev tp-light\">{PREV}</span>");
    let dark_prev = format!("<span class=\"theme-prev tp-dark\">{PREV}</span>");
    let auto_prev = format!(
        "<span class=\"theme-prev tp-auto\"><span class=\"tp-half tp-light\">{PREV}</span><span class=\"tp-half tp-dark\">{PREV}</span></span>"
    );
    let appearance = settings_card(
        txt.theme_label,
        txt.appearance_desc,
        &format!(
            "<div class=\"choice-grid three\" role=\"group\" aria-label=\"{}\">{}{}{}</div>",
            txt.theme_label,
            theme_choice("light", txt.theme_light, SUN_ICON_SVG, &light_prev),
            theme_choice("dark", txt.theme_dark, MOON_ICON_SVG, &dark_prev),
            theme_choice("auto", txt.theme_auto, MONITOR_ICON_SVG, &auto_prev),
        ),
    );

    let lang_choice = |code: &str, label: &str, active: bool| {
        let cls = if active { "choice inline active" } else { "choice inline" };
        let pressed = if active { "true" } else { "false" };
        format!(
            "<button type=\"submit\" name=\"lang\" value=\"{code}\" class=\"{cls}\" aria-pressed=\"{pressed}\">\
               <span class=\"choice-label\"><span class=\"lang-code\">{}</span>{label}</span>\
               <span class=\"choice-check\">{CHECK_ICON_SVG}</span>\
             </button>",
            code.to_ascii_uppercase()
        )
    };
    let language = settings_card(
        txt.col_lang,
        txt.language_desc,
        &format!(
            "<form method=\"post\" action=\"/actions/lang\"><div class=\"choice-grid two\">{}{}</div></form>",
            lang_choice("en", "English", lang == Lang::En),
            lang_choice("de", "Deutsch", lang == Lang::De),
        ),
    );

    let view_choice = |value: &str, label: &str, icon: &str| {
        format!(
            "<button type=\"button\" class=\"choice inline\" data-view-choice=\"{value}\" onclick=\"pickView('{value}')\" aria-pressed=\"false\">\
               <span class=\"choice-label\">{icon}{label}</span>\
               <span class=\"choice-check\">{CHECK_ICON_SVG}</span>\
             </button>"
        )
    };
    let file_list = settings_card(
        txt.default_view_title,
        txt.default_view_desc,
        &format!(
            "<div class=\"choice-grid two\">{}{}</div>",
            view_choice("list", txt.view_list, LIST_ICON_SVG),
            view_choice("grid", txt.view_grid, GRID_ICON_SVG),
        ),
    );

    let server = public_boiler_url.trim_end_matches('/');
    let webdav = format!(
        "{server}/remote.php/dav/files/{}/",
        urlencoding::encode(&me.username)
    );
    let copy_field = |id: &str, label: &str, value: &str| {
        let v = html_escape(value);
        format!(
            "<div class=\"field\"><label for=\"{id}\">{label}</label>\
               <div class=\"copy-field\">\
                 <input type=\"text\" id=\"{id}\" value=\"{v}\" readonly onclick=\"this.select()\"/>\
                 <button type=\"button\" class=\"btn-outline\" onclick=\"copyValue('{id}',this)\" data-done=\"{done}\">{COPY_ICON_SVG}<span>{copy}</span></button>\
               </div>\
             </div>",
            done = txt.copied_label,
            copy = txt.copy_btn,
        )
    };
    let connect = settings_card(
        txt.connect_title,
        txt.connect_desc,
        &format!(
            "{}{}",
            copy_field("c-server", txt.server_url_label, server),
            copy_field("c-webdav", txt.webdav_url_label, &webdav),
        ),
    );

    let docs_row = me
        .docs_url
        .as_deref()
        .filter(|u| is_safe_http_url(u))
        .map(|u| {
            let lbl = match lang {
                Lang::De => "Dokumentation",
                Lang::En => "Documentation",
            };
            format!(
                "<dt>{lbl}</dt><dd><a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">{} ↗</a></dd>",
                html_escape(u),
                html_escape(u)
            )
        })
        .unwrap_or_default();
    let about = settings_card(
        txt.about_title,
        "Mokka Barista",
        &format!(
            "<dl class=\"kv\"><dt>{}</dt><dd>Web UI (crema) v{}</dd><dt>{}</dt><dd>@{}</dd>{docs_row}</dl>",
            txt.version_label,
            env!("CARGO_PKG_VERSION"),
            txt.username_label,
            html_escape(&me.username),
        ),
    );

    let script = r#"<script>
function markChoices(attr, value){
  document.querySelectorAll('['+attr+']').forEach(function(b){
    var on = b.getAttribute(attr) === value;
    b.classList.toggle('active', on);
    b.setAttribute('aria-pressed', on ? 'true' : 'false');
  });
}
function pickTheme(v){ applyThemePref(v); markChoices('data-theme-choice', v); }
function pickView(v){ localStorage.setItem('mokka_view_mode', v); markChoices('data-view-choice', v); }
function copyValue(id, btn){
  var inp = document.getElementById(id);
  var done = function(){
    var span = btn.querySelector('span'); var old = span.textContent;
    span.textContent = btn.getAttribute('data-done');
    setTimeout(function(){ span.textContent = old; }, 1500);
  };
  if (navigator.clipboard && window.isSecureContext) {
    navigator.clipboard.writeText(inp.value).then(done);
  } else {
    inp.select(); document.execCommand('copy'); done();
  }
}
markChoices('data-theme-choice', localStorage.getItem('mokka_theme_pref') || 'auto');
markChoices('data-view-choice', localStorage.getItem('mokka_view_mode') || 'list');
</script>"#;

    let mcp_section = if me.mcp_enabled {
        let mcp_url = format!("{}/mcp", server.trim_end_matches('/'));
        let (
            lbl_title,
            lbl_desc,
            lbl_new,
            lbl_name,
            lbl_exp,
            lbl_scopes,
            lbl_create,
            lbl_revoke,
            lbl_once,
            lbl_snippet,
            lbl_audit,
            lbl_no_tok,
            lbl_no_audit,
        ) = match lang {
            Lang::De => (
                "MCP & API-Tokens",
                "Erstelle Personal Access Tokens (PAT) für AI Agents (OpenCode, Claude, Cursor) mit feingranularen App-Scopes.",
                "Neues Token erstellen",
                "Token-Name (z. B. OpenCode Laptop)",
                "Ablaufdatum",
                "Berechtigungen (Scopes)",
                "Token erstellen",
                "Widerrufen",
                "Dieses Token wird nur ein einziges Mal angezeigt – jetzt kopieren:",
                "MCP-Client-Konfiguration (JSON):",
                "Letzte MCP-Aktivitäten",
                "Noch keine API-Tokens angelegt.",
                "Noch keine MCP-Aufrufe protokolliert.",
            ),
            Lang::En => (
                "MCP & API Tokens",
                "Create Personal Access Tokens (PAT) for AI Agents (OpenCode, Claude, Cursor) with fine-grained app scopes.",
                "Create new token",
                "Token name (e.g. OpenCode Laptop)",
                "Expiration",
                "Permissions (Scopes)",
                "Create token",
                "Revoke",
                "This token is shown only once — copy it now:",
                "MCP client configuration (JSON):",
                "Recent MCP activity",
                "No API tokens created yet.",
                "No MCP tool calls logged yet.",
            ),
        };
        let created_html = if let Some(ct) = created_token {
            let snippet = serde_json::json!({
                "mcpServers": {
                    "mokka-barista": {
                        "url": mcp_url,
                        "headers": {
                            "Authorization": format!("Bearer {}", ct.secret)
                        }
                    }
                }
            });
            let snippet_str = serde_json::to_string_pretty(&snippet).unwrap_or_default();
            format!(
                "<div class=\"alert alert-ok\" style=\"flex-direction:column;align-items:stretch;gap:.5rem;margin-bottom:1rem\">\
                   <strong>{lbl_once}</strong>\
                   {}\
                   <label style=\"font-size:.82rem;font-weight:600\">{lbl_snippet}</label>\
                   <textarea id=\"mcp-snippet\" rows=\"8\" readonly style=\"font-family:monospace;font-size:.78rem;width:100%;box-sizing:border-box\">{}</textarea>\
                 </div>",
                copy_field("new-pat-secret", "Personal Access Token", &ct.secret),
                html_escape(&snippet_str)
            )
        } else {
            String::new()
        };

        let mut tok_rows = String::new();
        for tk in &tokens_resp.tokens {
            let tid = urlencoding::encode(&tk.id);
            let scopes_chips: String = tk
                .scopes
                .iter()
                .map(|s| format!("<span class=\"chip\">{}</span>", html_escape(s)))
                .collect();
            let last_used = tk
                .last_used_at
                .map(|ts| format_mtime(ts, lang))
                .unwrap_or_else(|| "—".to_string());
            let exp = tk
                .expires_at
                .map(|ts| format_mtime(ts, lang))
                .unwrap_or_else(|| "∞".to_string());
            tok_rows.push_str(&format!(
                "<tr><td><strong>{}</strong><div class=\"hint\"><code>{}…</code></div></td>\
                   <td><div class=\"chips\">{scopes_chips}</div></td>\
                   <td>{exp}</td><td>{last_used}</td>\
                   <td><form method=\"post\" action=\"/settings/tokens/{tid}/delete\"><button type=\"submit\" class=\"btn-outline btn-sm\">{lbl_revoke}</button></form></td></tr>",
                html_escape(&tk.name),
                html_escape(&tk.prefix),
            ));
        }
        let tok_table = if tok_rows.is_empty() {
            format!("<p class=\"hint\">{lbl_no_tok}</p>")
        } else {
            format!("<div class=\"table-wrap\"><table class=\"admin-table\"><tbody>{tok_rows}</tbody></table></div>")
        };

        let mut scope_boxes = String::new();
        for sc in &tokens_resp.available_scopes {
            let checked = if sc.ends_with(":read") { " checked" } else { "" };
            scope_boxes.push_str(&format!(
                "<label style=\"display:inline-flex;align-items:center;gap:.35rem;font-size:.85rem\">\
                   <input type=\"checkbox\" name=\"scope\" value=\"{}\"{checked}/> <code>{}</code>\
                 </label>",
                html_escape(sc),
                html_escape(sc)
            ));
        }

        let create_form = format!(
            "<form method=\"post\" action=\"/settings/tokens\" style=\"display:flex;flex-direction:column;gap:.65rem;margin-top:1rem;padding-top:1rem;border-top:1px solid var(--border)\">\
               <h4 style=\"margin:0\">{lbl_new}</h4>\
               <div style=\"display:flex;gap:.5rem;flex-wrap:wrap\">\
                 <input type=\"text\" name=\"name\" placeholder=\"{lbl_name}\" maxlength=\"80\" required style=\"flex:1;min-width:200px\"/>\
                 <select name=\"expires_in_days\" aria-label=\"{lbl_exp}\">\
                   <option value=\"30\">30 d</option>\
                   <option value=\"90\" selected>90 d</option>\
                   <option value=\"365\">1 y</option>\
                   <option value=\"0\">∞</option>\
                 </select>\
               </div>\
               <div><div class=\"hint\" style=\"margin-bottom:.3rem\">{lbl_scopes}</div>\
                 <div style=\"display:flex;flex-wrap:wrap;gap:.65rem\">{scope_boxes}</div></div>\
               <div><button type=\"submit\" class=\"btn-primary btn-sm\">{lbl_create}</button></div>\
             </form>"
        );

        let audit_html = if mcp_audit.is_empty() {
            format!("<h4 style=\"margin:1.1rem 0 .4rem\">{lbl_audit}</h4><p class=\"hint\">{lbl_no_audit}</p>")
        } else {
            let mut arows = String::new();
            for e in mcp_audit {
                let st = if e.ok { "OK" } else { "ERR" };
                arows.push_str(&format!(
                    "<tr><td>{}</td><td>{}</td><td><code>{}</code></td><td>{}</td><td>{st} ({} ms)</td></tr>",
                    format_mtime(e.created_at, lang),
                    html_escape(&e.token_name),
                    html_escape(&e.tool_name),
                    html_escape(&e.target),
                    e.duration_ms
                ));
            }
            format!(
                "<h4 style=\"margin:1.1rem 0 .4rem\">{lbl_audit}</h4>\
                 <div class=\"table-wrap\"><table class=\"admin-table\"><tbody>{arows}</tbody></table></div>"
            )
        };

        settings_card(
            lbl_title,
            lbl_desc,
            &format!(
                "{}{}{tok_table}{create_form}{audit_html}",
                copy_field("c-mcp-url", "MCP Endpoint", &mcp_url),
                created_html
            ),
        )
    } else {
        String::new()
    };

    // Client-side tabs: the page stays one form-free GET; the hash remembers the tab.
    let (l_general, l_clients, l_tokens, l_about) = match lang {
        Lang::De => ("Allgemein", "Verbinden", "API-Tokens", "Info"),
        Lang::En => ("General", "Connect", "API tokens", "About"),
    };
    let tab_btn = |key: &str, label: &str| {
        format!("<a class=\"tab\" href=\"#{key}\" data-settings-tab=\"{key}\" role=\"tab\">{label}</a>")
    };
    let tokens_tab = if mcp_section.is_empty() { String::new() } else { tab_btn("tokens", l_tokens) };
    let start_tab = if created_token.is_some() { "tokens" } else { "general" };
    let body = format!(
        "<div class=\"page-wrap\">\
           <div class=\"page-head\"><h1>{}</h1><p class=\"muted\">{}</p></div>\
           <nav class=\"tabs settings-tabs\" role=\"tablist\">{}{}{tokens_tab}{}</nav>\
           <div data-settings-pane=\"general\">{appearance}{language}{file_list}</div>\
           <div data-settings-pane=\"connect\">{connect}</div>\
           <div data-settings-pane=\"tokens\">{mcp_section}</div>\
           <div data-settings-pane=\"about\">{about}</div>\
         </div>{script}\
         <script>(function(){{\
           var tabs=document.querySelectorAll('[data-settings-tab]');\
           function show(k){{\
             if(!document.querySelector('[data-settings-tab=\"'+k+'\"]'))k='general';\
             tabs.forEach(function(t){{var on=t.dataset.settingsTab===k;t.classList.toggle('active',on);t.setAttribute('aria-selected',on?'true':'false');}});\
             document.querySelectorAll('[data-settings-pane]').forEach(function(p){{p.hidden=p.dataset.settingsPane!==k;}});\
           }}\
           tabs.forEach(function(t){{t.addEventListener('click',function(e){{e.preventDefault();history.replaceState(null,'','#'+t.dataset.settingsTab);show(t.dataset.settingsTab);}});}});\
           window.addEventListener('hashchange',function(){{show((location.hash||'').slice(1));}});\
           show((location.hash||'').slice(1)||'{start_tab}');\
         }})();</script>",
        txt.settings_title,
        txt.settings_subtitle,
        tab_btn("general", l_general),
        tab_btn("connect", l_clients),
        tab_btn("about", l_about),
    );
    shell_page(txt.settings_title, Some(me), spaces, lang, "settings", &body)
}

pub fn render_text_editor_html(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    entry: &DavEntry,
    content: &str,
    is_markdown: bool,
    saved: bool,
) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let name_esc = html_escape(&entry.name);
    let path_esc = html_escape(&entry.path);
    let nid_esc = html_escape(&entry.id);
    let content_esc = html_escape(content);
    let saved_badge = if saved {
        format!("<span class=\"chip-action\" style=\"border-color:#0CA678;color:#0CA678\">{}</span>", txt.saved_notice)
    } else {
        String::new()
    };

    let editor_block = if is_markdown {
        format!(
            "<div class=\"action-bar\" style=\"margin-bottom:.65rem;gap:.4rem\">\
               <button type=\"button\" id=\"btn-mode-syntax\" class=\"btn-primary\" onclick=\"setMdMode('syntax')\" title=\"{}\" aria-label=\"{}\">{CODE_ICON_SVG}</button>\
               <button type=\"button\" id=\"btn-mode-wysiwyg\" class=\"btn-outline\" onclick=\"setMdMode('wysiwyg')\" title=\"{}\" aria-label=\"{}\">{WYSIWYG_ICON_SVG}</button>\
             </div>\
             <div class=\"editor-wrap\">\
               <div id=\"md-syntax-wrap\" class=\"md-syntax-box\">\
                 <pre id=\"md-hl\" class=\"md-syntax-hl\" aria-hidden=\"true\"></pre>\
                 <textarea id=\"md-raw\" class=\"md-syntax-ta\" name=\"content\" oninput=\"syncHighlight()\" onscroll=\"syncScroll()\">{content_esc}</textarea>\
               </div>\
               <div id=\"md-wysiwyg-wrap\" style=\"display:none\">\
                 <div class=\"wysiwyg-bar\">\
                   <button type=\"button\" class=\"chip-action\" onclick=\"fmt('formatBlock','H1')\">H1</button>\
                   <button type=\"button\" class=\"chip-action\" onclick=\"fmt('formatBlock','H2')\">H2</button>\
                   <button type=\"button\" class=\"chip-action\" onclick=\"fmt('bold')\"><strong>B</strong></button>\
                   <button type=\"button\" class=\"chip-action\" onclick=\"fmt('italic')\"><em>I</em></button>\
                   <button type=\"button\" class=\"chip-action\" onclick=\"fmt('insertUnorderedList')\">List</button>\
                 </div>\
                 <div id=\"md-wysiwyg\" class=\"wysiwyg-area\" contenteditable=\"true\"></div>\
               </div>\
             </div>",
            txt.mode_text_syntax, txt.mode_text_syntax, txt.mode_wysiwyg, txt.mode_wysiwyg
        )
    } else {
        format!("<div class=\"editor-wrap\"><textarea class=\"editor-textarea\" name=\"content\">{content_esc}</textarea></div>")
    };

    let md_script = if is_markdown {
        r#"
        var curMdMode = 'syntax';
        function escHtml(s){ return s.replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;'); }
        function highlightMd(src){
          return escHtml(src)
            .replace(/^(#{1,6}\s.*)$/gm, '<span class="hl-h">$1</span>')
            .replace(/\*\*(.+?)\*\*/g, '<span class="hl-b">**$1**</span>')
            .replace(/\*(.+?)\*/g, '<span class="hl-i">*$1*</span>')
            .replace(/`([^`]+)`/g, '<span class="hl-c">`$1`</span>')
            .replace(/\[([^\]]+)\]\(([^)]+)\)/g, '<span class="hl-l">[$1]($2)</span>');
        }
        function syncHighlight(){
          var ta = document.getElementById('md-raw');
          var hl = document.getElementById('md-hl');
          if (ta && hl) hl.innerHTML = highlightMd(ta.value) + '\n';
        }
        function syncScroll(){
          var ta = document.getElementById('md-raw');
          var hl = document.getElementById('md-hl');
          if (ta && hl){ hl.scrollTop = ta.scrollTop; hl.scrollLeft = ta.scrollLeft; }
        }
        function mdToHtml(md){
          return md.split('\n').map(function(line){
            var t = escHtml(line);
            if (/^###\s+/.test(t)) return '<h3>'+t.replace(/^###\s+/,'')+'</h3>';
            if (/^##\s+/.test(t)) return '<h2>'+t.replace(/^##\s+/,'')+'</h2>';
            if (/^#\s+/.test(t)) return '<h1>'+t.replace(/^#\s+/,'')+'</h1>';
            if (/^-\s+/.test(t)) return '<li>'+t.replace(/^-\s+/,'')+'</li>';
            t = t.replace(/\*\*(.+?)\*\*/g,'<strong>$1</strong>').replace(/\*(.+?)\*/g,'<em>$1</em>').replace(/`([^`]+)`/g,'<code>$1</code>');
            return t ? '<p>'+t+'</p>' : '<p><br></p>';
          }).join('');
        }
        function htmlToMd(el){
          var lines = [];
          el.childNodes.forEach(function(n){
            var tag = (n.tagName || '').toUpperCase();
            var txt = (n.textContent || '').replace(/\u00a0/g,' ');
            if (tag === 'H1') lines.push('# ' + txt);
            else if (tag === 'H2') lines.push('## ' + txt);
            else if (tag === 'H3') lines.push('### ' + txt);
            else if (tag === 'LI') lines.push('- ' + txt);
            else if (tag === 'UL') n.querySelectorAll('li').forEach(function(li){ lines.push('- ' + li.textContent); });
            else {
              var inner = (n.innerHTML || escHtml(txt))
                .replace(/<(strong|b)>(.*?)<\/\1>/gi, '**$2**').replace(/<(em|i)>(.*?)<\/\1>/gi, '*$2*')
                .replace(/<code>(.*?)<\/code>/gi, '`$1`').replace(/<br\s*\/?>/gi, '').replace(/<[^>]+>/g, '');
              lines.push(inner.replace(/&amp;/g,'&').replace(/&lt;/g,'<').replace(/&gt;/g,'>'));
            }
          });
          return lines.join('\n');
        }
        function setMdMode(mode){
          var sw = document.getElementById('md-syntax-wrap');
          var ww = document.getElementById('md-wysiwyg-wrap');
          var ta = document.getElementById('md-raw');
          var wy = document.getElementById('md-wysiwyg');
          var b1 = document.getElementById('btn-mode-syntax');
          var b2 = document.getElementById('btn-mode-wysiwyg');
          if (mode === 'wysiwyg' && curMdMode !== 'wysiwyg'){
            wy.innerHTML = mdToHtml(ta.value); sw.style.display = 'none'; ww.style.display = 'block';
            b1.className = 'btn-outline'; b2.className = 'btn-primary'; curMdMode = 'wysiwyg';
          } else if (mode === 'syntax' && curMdMode !== 'syntax'){
            ta.value = htmlToMd(wy); syncHighlight(); ww.style.display = 'none'; sw.style.display = 'block';
            b1.className = 'btn-primary'; b2.className = 'btn-outline'; curMdMode = 'syntax';
          }
        }
        function fmt(cmd, val){ document.execCommand(cmd, false, val || null); }
        document.getElementById('text-edit-form').addEventListener('submit', function(){
          if (curMdMode === 'wysiwyg') document.getElementById('md-raw').value = htmlToMd(document.getElementById('md-wysiwyg'));
        });
        syncHighlight();
        "#
    } else {
        ""
    };

    let size_str = format_size(entry.size);
    let modified_str = format_mtime(entry.mtime, lang);
    let body = format!(
        "<div style=\"display:flex;align-items:flex-start;gap:1rem\">\
        <div style=\"flex:1;min-width:0\">\
        <form id=\"text-edit-form\" method=\"post\" action=\"/actions/save-text\">\
          <input type=\"hidden\" name=\"node_id\" value=\"{nid_esc}\"/>\
          <input type=\"hidden\" name=\"path\" value=\"{path_esc}\"/>\
          <div class=\"action-bar\" style=\"justify-content:space-between\">\
            <div style=\"display:flex;gap:.6rem;align-items:center\"><a class=\"chip-action\" href=\"/\">&larr; {}</a><strong>{name_esc}</strong>{saved_badge}</div>\
            <button class=\"btn-primary\" type=\"submit\">{}</button>\
          </div>\
          {editor_block}\
        </form>\
        </div>\
        <aside id=\"details-panel\" class=\"details-panel\">\
          <div class=\"details-head\"><span>{}</span><button type=\"button\" class=\"icon-btn\" onclick=\"toggleDetails(false)\" aria-label=\"Close\">&times;</button></div>\
          <div style=\"font-weight:600;word-break:break-word\">{path_esc}</div>\
          <div class=\"meta-grid\">\
            <span class=\"meta-k\">{}</span><span class=\"meta-v\">{modified_str}</span>\
            <span class=\"meta-k\">{}</span><span class=\"meta-v\">{size_str}</span>\
            <span class=\"meta-k\">{}</span><span class=\"meta-v\">{}</span>\
            <span class=\"meta-k\">ETag</span><span class=\"meta-v\">{}</span>\
            <span class=\"meta-k\">ID</span><span class=\"meta-v\">{nid_esc}</span>\
          </div>\
        </aside>\
        </div>\
        <script>(function(){{var p=document.getElementById('details-panel');if(p&&localStorage.getItem('mokka_details_open')==='1')p.classList.add('open');}})();{md_script}</script>",
        txt.back_btn, txt.save_btn, txt.details_title, txt.last_modified_label, txt.col_size, txt.content_type_label,
        html_escape(&entry.content_type), html_escape(&entry.etag),
    );
    shell_page(&entry.name, Some(me), spaces, lang, "files", &body)
}

fn format_mtime(ts: i64, lang: Lang) -> String {
    if ts <= 0 {
        return "-".to_string();
    }
    let secs_per_day = 86_400i64;
    let days = ts.div_euclid(secs_per_day);
    let rem = ts.rem_euclid(secs_per_day);
    let hour = rem / 3_600;
    let min = (rem % 3_600) / 60;
    let (year, month, day) = civil_from_days(days);
    match lang {
        Lang::De => format!("{day:02}.{month:02}.{year:04}, {hour:02}:{min:02}"),
        Lang::En => {
            const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
            let m_name = MONTHS[(month as usize).saturating_sub(1).min(11)];
            format!("{m_name} {day}, {year:04}, {hour:02}:{min:02}")
        }
    }
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m as u32, d as u32)
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

fn browse_href(path: &str) -> String {
    let norm = crate::dav_client::normalize_rel(path);
    if norm == "/" { "/".to_string() } else { format!("/browse{norm}") }
}

fn is_thumbnail_name(name: &str) -> bool {
    is_image_name(name) || name.to_lowercase().ends_with(".pdf")
}

fn is_image_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".avif", ".svg"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

pub fn is_markdown_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

pub fn is_text_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    [".txt", ".md", ".markdown", ".json", ".xml", ".yaml", ".yml", ".toml", ".csv", ".log", ".rs"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

pub fn html_escape(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use mokkabarista_core::model::GroupInfo;

    #[test]
    fn formats_mtime_with_l10n() {
        assert_eq!(format_mtime(1_700_000_000, Lang::De), "14.11.2023, 22:13");
        assert_eq!(format_mtime(1_700_000_000, Lang::En), "Nov 14, 2023, 22:13");
        assert_eq!(format_mtime(0, Lang::En), "-");
    }

    #[test]
    fn directory_renders_folders_before_files() {
        let me = MeInfo {
            user_id: "admin".to_string(),
            username: "admin".to_string(),
            display_name: "Admin".to_string(),
            role: "admin".to_string(),
            lang: "en".to_string(),
            has_avatar: false,
            apps: vec![],
            mcp_enabled: false,
            docs_url: None,
        };
        let entries = vec![
            DavEntry {
                id: "f1".to_string(), path: "/a_file.txt".to_string(), name: "a_file.txt".to_string(),
                is_dir: false, size: 10, content_type: "text/plain".to_string(), etag: "\"1\"".to_string(), mtime: 100,
            },
            DavEntry {
                id: "d1".to_string(), path: "/z_folder".to_string(), name: "z_folder".to_string(),
                is_dir: true, size: 0, content_type: "httpd/unix-directory".to_string(), etag: "\"2\"".to_string(), mtime: 100,
            },
        ];
        let mut favs = HashSet::new();
        favs.insert("f1".to_string());
        let html = render_directory_html(&me, &[], "/", &entries, &favs, false);
        let dir_pos = html.find("z_folder").unwrap();
        let file_pos = html.find("a_file.txt").unwrap();
        assert!(dir_pos < file_pos);
        assert!(html.contains("#F59F00"));
        assert!(html.contains("data-sort=\"size\""));
        assert!(html.contains("data-sort=\"mtime\""));
        assert!(html.contains("data-view=\"grid\""));
        assert!(html.contains("ctx-menu"));
        // Folder tiles, colored type icons and the trash action.
        assert!(html.contains("f-row is-dir"));
        assert!(html.contains("ft ft-text"));
        assert!(html.contains("data-act=\"trash\""));
        // Relative time with the exact date as tooltip.
        assert!(html.contains("title=\"Jan 1, 1970, 00:01\""));
    }

    #[test]
    fn space_breadcrumb_uses_space_name_instead_of_id() {
        let me = MeInfo {
            user_id: "admin".to_string(),
            username: "admin".to_string(),
            display_name: "Admin".to_string(),
            role: "admin".to_string(),
            lang: "de".to_string(),
            has_avatar: false,
            apps: vec![],
            mcp_enabled: false,
            docs_url: None,
        };
        let spaces = vec![SpaceInfo {
            id: "sp-uuid-123".to_string(),
            name: "Marketing".to_string(),
            root_id: "n-sp".to_string(),
            root_path: "/spaces/sp-uuid-123".to_string(),
            color: "#D9480F".to_string(),
            owner_id: "admin".to_string(),
            created_at: 100,
        }];
        let html = render_directory_html(&me, &spaces, "/spaces/sp-uuid-123/bilder", &[], &HashSet::new(), false);
        assert!(html.contains("data-drop=\"/spaces/sp-uuid-123\">Marketing</a>"));
        assert!(html.contains("<span class=\"crumb-cur\" aria-current=\"page\">bilder</span>"));
        assert!(!html.contains("sp-uuid-123</"), "space id must not show as text");
        // An empty folder gets its own state with upload buttons.
        assert!(html.contains("Dieser Ordner ist leer"));
        assert!(html.contains("data-upload=\"folder\""));
    }

    #[test]
    fn shared_list_resolves_target_names_instead_of_ids() {
        let targets = ShareTargets {
            users: vec![UserAccount {
                id: "u-uuid-1".to_string(),
                username: "alice".to_string(),
                display_name: "Alice Roaster".to_string(),
                email: "alice@local".to_string(),
                role: mokkabarista_core::model::UserRole::User,
                active: true,
                lang: "de".to_string(),
                created_at: 1,
            }],
            groups: vec![GroupInfo {
                id: "g-uuid-1".to_string(),
                name: "Baristas".to_string(),
                members: vec!["u-uuid-1".to_string()],
                disabled_apps: vec![],
                created_at: 1,
            }],
        };
        assert_eq!(
            resolve_target_name(ShareTargetKind::User, "u-uuid-1", &targets),
            "Alice Roaster"
        );
        assert_eq!(
            resolve_target_name(ShareTargetKind::Group, "g-uuid-1", &targets),
            "Baristas"
        );
    }

    #[test]
    fn snippet_escapes_html_and_converts_markers_to_mark() {
        let raw = "<script>alert(1)</script> \u{1}Rechnung\u{2} 2026";
        let html = render_snippet_html(raw);
        assert!(!html.contains("<script>"));
        assert!(html.contains("&lt;script&gt;"));
        assert!(html.contains("<mark>Rechnung</mark>"));
    }
}
