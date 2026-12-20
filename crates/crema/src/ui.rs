use std::collections::HashSet;

use mokkabarista_core::{
    model::{GroupInfo, ShareEntry, ShareTargetKind, SpaceInfo, UserAccount},
    wopi::{WopiSessionResponse, is_supported_office_file},
};

use crate::{
    MeInfo, SearchResponse, ShareTargets, SharedItem,
    dav_client::DavEntry,
    i18n::{Lang, Texts, t},
};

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

input[type="text"], input[type="password"], input[type="file"], input[type="search"], select, textarea, .oc-input {
  padding: .5rem .75rem;
  border-radius: 8px;
  border: 1px solid var(--border-strong);
  background: var(--surface);
  color: var(--foreground);
  font: inherit;
  font-size: .875rem;
  transition: border-color .15s, box-shadow .15s;
}
input[type="text"]:focus, input[type="password"]:focus, select:focus, textarea:focus, .oc-input:focus {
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
const CODE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>"##;
const WYSIWYG_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>"##;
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
                   <a class=\"nav-item\" style=\"flex:1;min-width:0\" href=\"{sp_href}\">{sp_icon}<span style=\"overflow:hidden;text-overflow:ellipsis;white-space:nowrap\">{sp_name}</span></a>\
                   <a class=\"icon-btn\" href=\"{sp_share}\" title=\"{}\" aria-label=\"{}\">{SHARE_ICON_SVG}</a>\
                 </div>",
                txt.shares_btn, txt.shares_btn
            ));
        }
        format!(
            "<div class=\"app\">\
               <aside class=\"side\" id=\"side\">\
                 <div class=\"side-head\">\
                   <a class=\"brand\" href=\"/\" aria-label=\"Mokka Barista\">{LOGO_SVG}{brand_inner}</a>\
                   <button type=\"button\" class=\"side-toggle\" onclick=\"document.getElementById('side').classList.toggle('open')\" aria-label=\"Menu\">{MENU_ICON_SVG}</button>\
                 </div>\
                 <div class=\"side-body\">\
                   <nav class=\"nav-list\">\
                     <a class=\"nav-item {files_act}\" href=\"/\">{NAV_FOLDER_ICON_SVG}<span>{}</span></a>\
                     <a class=\"nav-item {fav_act}\" href=\"/favorites\">{STAR_ICON_SVG}<span>{}</span></a>\
                     <a class=\"nav-item {shared_act}\" href=\"/shared\">{SHARE_ICON_SVG}<span>{}</span></a>\
                     <hr class=\"nav-sep\"/>\
                     <div class=\"nav-label\">{}</div>\
                     {spaces_nav}\
                     {admin_nav}\
                   </nav>\
                   <div class=\"side-foot\">\
                     <a class=\"nav-item{settings_nav_act}\" href=\"/settings\">{SETTINGS_ICON_SVG}<span>{settings_label}</span></a>\
                     <form method=\"post\" action=\"/logout\"><button class=\"nav-item\" type=\"submit\">{LOGOUT_ICON_SVG}<span>{}</span></button></form>\
                     <div class=\"sidebar-footer\">Mokka Barista Web UI · v{version}</div>\
                   </div>\
                 </div>\
               </aside>\
               <div class=\"content\">\
                 <header class=\"top-bar\">\
                   <form class=\"search-pill\" method=\"get\" action=\"/\" role=\"search\">\
                     {SEARCH_ICON_SVG}\
                     <input name=\"q\" placeholder=\"{}\" aria-label=\"{}\"/>\
                     <button class=\"search-btn\" type=\"submit\">{}</button>\
                   </form>\
                   <div class=\"top-actions\">{details_top_btn}{profile_menu_html}</div>\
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
            txt.personal_space, txt.favorites_label, txt.shares_btn, txt.spaces_section, txt.logout_btn,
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
}
document.addEventListener('click', function(e){
  if (!e.target.closest('.menu-wrap')) closeCtxMenus();
});
function openSpaceModal(){
  var sm = document.getElementById('space-modal');
  if (sm) sm.classList.add('open');
}
function toggleDetails(force){
  var p = document.getElementById('details-panel');
  if (!p) return;
  var open = (typeof force === 'boolean') ? force : !p.classList.contains('open');
  p.classList.toggle('open', open);
  localStorage.setItem('mokka_details_open', open ? '1' : '0');
}
"#;

    format!(
        "<!doctype html><html lang=\"{}\">\
        <head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
        <meta name=\"theme-color\" content=\"#0B2545\">\
        <link rel=\"icon\" href=\"/favicon.ico\" sizes=\"32x32\"/>\
        <link rel=\"icon\" type=\"image/svg+xml\" href=\"/favicon.svg\"/>\
        <link rel=\"apple-touch-icon\" href=\"/apple-touch-icon.png\"/>\
        <link rel=\"manifest\" href=\"/manifest.webmanifest\"/>\
        <link rel=\"preload\" href=\"/assets/fonts/geist-latin.woff2\" as=\"font\" type=\"font/woff2\" crossorigin/>\
        <title>{title_esc} — Mokka Barista</title><style>{THEME_CSS}</style><script>{theme_js}</script></head>\
        <body>{main_shell}</body></html>",
        txt.html_lang
    )
}

pub fn render_login_html(lang: Lang, invalid_creds: bool) -> String {
    let txt = t(lang);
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
) -> String {
    render_browser_inner(me, spaces, current_path, entries, fav_ids, false)
}

pub fn render_favorites_html(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    entries: &[DavEntry],
    fav_ids: &HashSet<String>,
) -> String {
    render_browser_inner(me, spaces, "/favorites", entries, fav_ids, true)
}

fn render_browser_inner(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    current_path: &str,
    entries: &[DavEntry],
    fav_ids: &HashSet<String>,
    is_favorites_view: bool,
) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let escaped_path = html_escape(current_path);
    let mut table_rows = String::new();
    let mut grid_cards = String::new();
    let mut file_count = 0usize;
    let mut folder_count = 0usize;
    let mut total_bytes = 0u64;

    let mut sorted_entries: Vec<&DavEntry> = entries
        .iter()
        .filter(|e| !(current_path == "/" && e.path == "/spaces"))
        .collect();
    sorted_entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    let mut dest_opts = format!("<option value=\"/\">{} (/)</option>", txt.personal_space);
    for sp in spaces {
        dest_opts.push_str(&format!(
            "<option value=\"{}\">Space: {}</option>",
            html_escape(&sp.root_path),
            html_escape(&sp.name)
        ));
    }
    for e in &sorted_entries {
        if e.is_dir {
            dest_opts.push_str(&format!(
                "<option value=\"{}\">{}</option>",
                html_escape(&e.path),
                html_escape(&e.path)
            ));
        }
    }

    for entry in sorted_entries {
        if entry.is_dir {
            folder_count += 1;
        } else {
            file_count += 1;
            total_bytes += entry.size;
        }
        let name_esc = html_escape(&entry.name);
        let path_esc = html_escape(&entry.path);
        let is_img = !entry.is_dir && is_thumbnail_name(&entry.name);

        let icon = if is_img {
            format!(
                "<img class=\"thumb-sm\" src=\"/api/thumbnails/{}?path={}&etag={}\" alt=\"\" loading=\"lazy\" onerror=\"this.style.display='none';this.nextElementSibling.style.display='inline-flex'\"/><span style=\"display:none\">{FILE_ICON_SVG}</span>",
                urlencoding::encode(&entry.id),
                urlencoding::encode(&entry.path),
                urlencoding::encode(&entry.etag),
            )
        } else if entry.is_dir {
            FOLDER_ICON_SVG.to_string()
        } else {
            FILE_ICON_SVG.to_string()
        };

        let link = if entry.is_dir {
            format!("<a href=\"{}\">{name_esc}</a>", browse_href(&entry.path))
        } else if is_supported_office_file(&entry.name) {
            format!(
                "<a href=\"/edit/{}?path={}\">{name_esc}</a>",
                urlencoding::encode(&entry.id),
                urlencoding::encode(&entry.path)
            )
        } else if is_text_name(&entry.name) {
            format!(
                "<a href=\"/text-edit/{}?path={}\">{name_esc}</a>",
                urlencoding::encode(&entry.id),
                urlencoding::encode(&entry.path)
            )
        } else {
            format!(
                "<a href=\"/preview/{}?path={}\">{name_esc}</a>",
                urlencoding::encode(&entry.id),
                urlencoding::encode(&entry.path)
            )
        };

        let size_str = if entry.is_dir { "-".to_string() } else { format_size(entry.size) };
        let modified_str = if entry.mtime > 0 { format_mtime(entry.mtime, lang) } else { "-".to_string() };

        let edit_item = if !entry.is_dir && is_supported_office_file(&entry.name) {
            format!(
                "<a class=\"menu-item\" href=\"/edit/{}?path={}\">{EDIT_ICON_SVG}<span>Collabora</span></a>",
                urlencoding::encode(&entry.id), urlencoding::encode(&entry.path)
            )
        } else if !entry.is_dir && is_text_name(&entry.name) {
            format!(
                "<a class=\"menu-item\" href=\"/text-edit/{}?path={}\">{EDIT_ICON_SVG}<span>Editor</span></a>",
                urlencoding::encode(&entry.id), urlencoding::encode(&entry.path)
            )
        } else {
            String::new()
        };

        let download_item = if !entry.is_dir {
            format!(
                "<a class=\"menu-item\" href=\"/api/download?path={}\">{DOWNLOAD_ICON_SVG}<span>Download</span></a>",
                urlencoding::encode(&entry.path)
            )
        } else {
            String::new()
        };

        let info_btn = format!(
            "<button type=\"button\" class=\"icon-btn\" onclick=\"openDetails(this.closest('[data-path]'))\" title=\"{}\" aria-label=\"{}\">{INFO_ICON_SVG}</button>",
            txt.details_title, txt.details_title
        );

        let share_btn = format!(
            "<a class=\"icon-btn\" href=\"/shares/{}?path={}\" title=\"{}\" aria-label=\"{}\">{SHARE_ICON_SVG}</a>",
            urlencoding::encode(&entry.id), urlencoding::encode(&entry.path),
            txt.shares_btn, txt.shares_btn
        );

        let is_fav = fav_ids.contains(&entry.id);
        let (fav_action, fav_label, fav_icon) = if is_fav {
            ("remove", txt.remove_favorite, STAR_FILLED_ICON_SVG)
        } else {
            ("add", txt.add_favorite, STAR_ICON_SVG)
        };
        let fav_badge = if is_fav { STAR_FILLED_ICON_SVG } else { "" };
        let fav_form = format!(
            "<form method=\"post\" action=\"/actions/favorite\" style=\"margin:0\">\
               <input type=\"hidden\" name=\"node_id\" value=\"{}\"/>\
               <input type=\"hidden\" name=\"action\" value=\"{fav_action}\"/>\
               <input type=\"hidden\" name=\"back\" value=\"{escaped_path}\"/>\
               <button type=\"submit\" class=\"menu-item\">{fav_icon}<span>{fav_label}</span></button>\
             </form>",
            html_escape(&entry.id)
        );

        let more_menu = format!(
            "<div class=\"menu-wrap\">\
               <button type=\"button\" class=\"icon-btn\" onclick=\"toggleCtxMenu(event,this)\" title=\"...\" aria-label=\"More\">{MORE_ICON_SVG}</button>\
               <div class=\"dropdown-menu ctx-menu\">\
                 <button type=\"button\" class=\"menu-item\" onclick=\"openRenameModal(this.closest('[data-path]'))\">{EDIT_ICON_SVG}<span>{}</span></button>\
                 <button type=\"button\" class=\"menu-item\" onclick=\"openTransfer(this.closest('[data-path]'),'move')\">{MOVE_ICON_SVG}<span>{}</span></button>\
                 <button type=\"button\" class=\"menu-item\" onclick=\"openTransfer(this.closest('[data-path]'),'copy')\">{COPY_ICON_SVG}<span>{}</span></button>\
                 {fav_form}{edit_item}{download_item}\
                 <form method=\"post\" action=\"/actions/delete\" style=\"margin:0\">\
                   <input type=\"hidden\" name=\"path\" value=\"{path_esc}\"/>\
                   <input type=\"hidden\" name=\"back\" value=\"{escaped_path}\"/>\
                   <button type=\"submit\" class=\"menu-item\" style=\"color:var(--oc-danger)\">{DELETE_ICON_SVG}<span>{}</span></button>\
                 </form>\
               </div>\
             </div>",
            txt.rename_label, txt.move_label, txt.copy_label, txt.delete_btn
        );

        let data_attrs = format!(
            "data-id=\"{}\" data-name=\"{name_esc}\" data-path=\"{path_esc}\" data-size=\"{size_str}\" data-bytes=\"{}\" data-mtime=\"{}\" data-modified=\"{modified_str}\" data-ctype=\"{}\" data-etag=\"{}\" data-is-dir=\"{}\" data-is-img=\"{is_img}\"",
            html_escape(&entry.id), entry.size, entry.mtime,
            html_escape(&entry.content_type), html_escape(&entry.etag),
            if entry.is_dir { "1" } else { "0" },
        );

        table_rows.push_str(&format!(
            "<tr {data_attrs}>\
             <td><input type=\"checkbox\" class=\"row-chk\" onchange=\"syncBulkBar(this)\" aria-label=\"Select\"/></td>\
             <td><div class=\"name-cell\">{icon} {link} {fav_badge}</div></td>\
             <td class=\"muted nowrap\">{size_str}</td>\
             <td class=\"muted nowrap\">{modified_str}</td>\
             <td><div class=\"row-actions\">{info_btn}{share_btn}{more_menu}</div></td></tr>"
        ));

        let grid_preview = if is_img {
            format!(
                "<img src=\"/api/thumbnails/{}?path={}&etag={}\" alt=\"{name_esc}\" loading=\"lazy\" onerror=\"this.style.display='none';this.nextElementSibling.style.display='inline-flex'\"/><span style=\"display:none\">{FILE_ICON_SVG}</span>",
                urlencoding::encode(&entry.id), urlencoding::encode(&entry.path), urlencoding::encode(&entry.etag),
            )
        } else if entry.is_dir {
            FOLDER_ICON_SVG.to_string()
        } else {
            FILE_ICON_SVG.to_string()
        };

        grid_cards.push_str(&format!(
            "<div class=\"grid-card\" {data_attrs}>\
               <div class=\"grid-preview\" style=\"position:relative\">\
                 <input type=\"checkbox\" class=\"row-chk\" onchange=\"syncBulkBar(this)\" style=\"position:absolute;top:8px;left:8px\" aria-label=\"Select\"/>\
                 {grid_preview}\
               </div>\
               <div class=\"grid-body\">\
                 <div class=\"grid-title\" style=\"display:flex;align-items:center;gap:.35rem\"><span style=\"overflow:hidden;text-overflow:ellipsis\">{link}</span>{fav_badge}</div>\
                 <div class=\"grid-meta\"><span>{size_str}</span><div class=\"row-actions\">{info_btn}{share_btn}{more_menu}</div></div>\
               </div>\
             </div>"
        ));
    }

    if table_rows.is_empty() {
        let empty_msg = if is_favorites_view { txt.no_favorites } else { txt.empty_dir };
        table_rows.push_str(&format!("<tr><td colspan=\"5\" class=\"muted\">{empty_msg}</td></tr>"));
    }

    let active_space = spaces.iter().find(|sp| {
        current_path == sp.root_path || current_path.starts_with(&format!("{}/", sp.root_path))
    });
    let crumb = if is_favorites_view {
        txt.favorites_label.to_string()
    } else if let Some(sp) = active_space {
        let sp_name = html_escape(&sp.name);
        let tail = current_path.strip_prefix(&sp.root_path).unwrap_or("").trim_start_matches('/');
        if tail.is_empty() {
            sp_name
        } else {
            format!("<a href=\"{}\">{sp_name}</a> / {}", browse_href(&sp.root_path), html_escape(tail))
        }
    } else if current_path == "/" {
        txt.personal_space.to_string()
    } else {
        format!("<a href=\"/\">{}</a> / {}", txt.personal_space, html_escape(current_path.trim_start_matches('/')))
    };

    let summary = format!(
        "{} {} ({}) — {} {}, {} {}",
        file_count + folder_count, txt.items_label, format_size(total_bytes),
        file_count, txt.files_word, folder_count, txt.folders_word
    );

    let office_menu = office_submenu_html(txt);

    let body = format!(
        "<div style=\"display:flex;align-items:flex-start;gap:1rem\">\
         <div id=\"main-drop-area\" style=\"flex:1;min-width:0\">\
         <div class=\"breadcrumbs\">{crumb}</div>\
         <div class=\"action-bar\" style=\"justify-content:space-between\">\
           <div style=\"display:flex;gap:.75rem;flex-wrap:wrap;align-items:center\">\
             <div class=\"menu-wrap\">\
               <button type=\"button\" class=\"btn-primary\" onclick=\"toggleNewMenu(event)\">{}</button>\
               <div id=\"new-menu\" class=\"dropdown-menu\">\
                 <button type=\"button\" class=\"menu-item\" onclick=\"openCreateModal('mkdir')\">{FOLDER_ICON_SVG}<span>{}</span></button>\
                 <button type=\"button\" class=\"menu-item\" onclick=\"openCreateModal('mkfile')\">{FILE_ICON_SVG}<span>{}</span></button>\
                 <button type=\"button\" class=\"menu-item\" onclick=\"openCreateModal('mktxt')\">{FILE_ICON_SVG}<span>{}</span></button>\
                 <button type=\"button\" class=\"menu-item\" onclick=\"openCreateModal('mkmd')\">{CODE_ICON_SVG}<span>{}</span></button>\
                 {office_menu}\
                 <button type=\"button\" class=\"menu-item\" onclick=\"openSpaceModalFromMenu()\">{FOLDER_ICON_SVG}<span>{}</span></button>\
               </div>\
             </div>\
             <button type=\"button\" class=\"btn-outline\" onclick=\"openUploadModal()\">&uarr; {}</button>\
           </div>\
           <div class=\"view-seg\" role=\"group\" aria-label=\"View mode\">\
             <button type=\"button\" id=\"btn-view-list\" class=\"active\" onclick=\"setViewMode('list')\" title=\"List\" aria-label=\"List\">{LIST_ICON_SVG}</button>\
             <button type=\"button\" id=\"btn-view-grid\" onclick=\"setViewMode('grid')\" title=\"Grid\" aria-label=\"Grid\">{GRID_ICON_SVG}</button>\
           </div>\
         </div>\
         <div id=\"create-modal\" class=\"modal-backdrop\" onclick=\"if(event.target===this)closeModals()\">\
           <div class=\"modal-card\">\
             <h3 id=\"create-title\" style=\"margin-top:0\"></h3>\
             <form id=\"create-form\" method=\"post\" action=\"/actions/mkdir\">\
               <input type=\"hidden\" name=\"parent\" value=\"{escaped_path}\"/>\
               <input type=\"hidden\" id=\"create-ext-input\" name=\"ext\" value=\"\"/>\
               <input id=\"create-name-input\" type=\"text\" name=\"name\" style=\"width:100%\" required/>\
               <div class=\"modal-actions\">\
                 <button type=\"button\" class=\"btn-outline\" onclick=\"closeModals()\">{}</button>\
                 <button type=\"submit\" class=\"btn-primary\">{}</button>\
               </div>\
             </form>\
           </div>\
         </div>\
         <div id=\"rename-modal\" class=\"modal-backdrop\" onclick=\"if(event.target===this)closeModals()\">\
           <div class=\"modal-card\">\
             <h3 style=\"margin-top:0\">{}</h3>\
             <form method=\"post\" action=\"/actions/rename\">\
               <input type=\"hidden\" id=\"ren-src\" name=\"src_path\"/>\
               <input type=\"hidden\" name=\"back\" value=\"{escaped_path}\"/>\
               <input id=\"ren-name\" type=\"text\" name=\"new_name\" style=\"width:100%\" required/>\
               <div class=\"modal-actions\">\
                 <button type=\"button\" class=\"btn-outline\" onclick=\"closeModals()\">{}</button>\
                 <button type=\"submit\" class=\"btn-primary\">{}</button>\
               </div>\
             </form>\
           </div>\
         </div>\
         <div id=\"upload-modal\" class=\"modal-backdrop\" onclick=\"if(event.target===this)closeModals()\">\
           <div class=\"modal-card\">\
             <h3 style=\"margin-top:0\">{}</h3>\
             <form id=\"upload-form\" method=\"post\" action=\"/actions/upload\" enctype=\"multipart/form-data\">\
               <input type=\"hidden\" name=\"parent\" value=\"{escaped_path}\"/>\
               <div id=\"upload-box\" class=\"drop-zone\">\
                 <p class=\"muted\" style=\"margin:0 0 .6rem 0;font-size:.86rem\">{}</p>\
                 <input id=\"upload-input\" type=\"file\" name=\"file\" multiple required/>\
               </div>\
               <div class=\"modal-actions\">\
                 <button type=\"button\" class=\"btn-outline\" onclick=\"closeModals()\">{}</button>\
                 <button type=\"submit\" class=\"btn-primary\">{}</button>\
               </div>\
             </form>\
           </div>\
         </div>\
         <div id=\"bulk-bar\" class=\"inline-panel\" style=\"display:none;justify-content:space-between\">\
           <div style=\"display:flex;align-items:center;gap:.5rem;flex-wrap:wrap\">\
             <strong><span id=\"bulk-count\">0</span> {}</strong>\
             <button type=\"button\" class=\"btn-outline\" onclick=\"submitBulk('favorite')\">{STAR_ICON_SVG} {}</button>\
             <button type=\"button\" class=\"btn-outline\" onclick=\"openBulkTransfer('move')\">{MOVE_ICON_SVG} {}</button>\
             <button type=\"button\" class=\"btn-outline\" onclick=\"openBulkTransfer('copy')\">{COPY_ICON_SVG} {}</button>\
             <button type=\"button\" class=\"btn-danger\" onclick=\"submitBulk('delete')\">{}</button>\
           </div>\
           <form id=\"bulk-form\" method=\"post\" action=\"/actions/bulk\" style=\"display:none;gap:.5rem;align-items:center;flex-wrap:wrap;width:100%\">\
             <input type=\"hidden\" name=\"action\" id=\"bulk-action\"/>\
             <input type=\"hidden\" name=\"paths\" id=\"bulk-paths\"/>\
             <input type=\"hidden\" name=\"ids\" id=\"bulk-ids\"/>\
             <input type=\"hidden\" name=\"back\" value=\"{escaped_path}\"/>\
             <select onchange=\"document.getElementById('bulk-dst').value=this.value\">{dest_opts}</select>\
             <input type=\"text\" name=\"dst_dir\" id=\"bulk-dst\" placeholder=\"{}\" style=\"flex:1;min-width:200px\"/>\
             <button type=\"submit\" class=\"btn-primary\">{}</button>\
           </form>\
         </div>\
         <div id=\"transfer-box\" class=\"inline-panel\" style=\"display:none\">\
           <form method=\"post\" action=\"/actions/transfer\" style=\"display:flex;gap:.5rem;margin:0;align-items:center;flex-wrap:wrap;width:100%\">\
             <input type=\"hidden\" name=\"src\" id=\"tr-src\"/>\
             <input type=\"hidden\" name=\"back\" value=\"{escaped_path}\"/>\
             <select name=\"mode\" id=\"tr-mode\">\
               <option value=\"move\">{}</option>\
               <option value=\"copy\">{}</option>\
             </select>\
             <span id=\"tr-src-label\" class=\"muted\" style=\"font-size:.85rem\"></span>\
             <span>&rarr;</span>\
             <select onchange=\"pickTransferDest(this.value)\">{dest_opts}</select>\
             <input type=\"text\" name=\"dst\" id=\"tr-dst\" placeholder=\"{}\" style=\"flex:1;min-width:200px\" required/>\
             <button class=\"btn-primary\" type=\"submit\">{}</button>\
             <button type=\"button\" class=\"btn-outline\" onclick=\"document.getElementById('transfer-box').style.display='none'\">&times;</button>\
           </form>\
         </div>\
         <div id=\"list-view\">\
           <table id=\"file-table\"><thead><tr>\
             <th style=\"width:32px\"><input type=\"checkbox\" id=\"select-all\" onclick=\"toggleAllSelect(this)\" aria-label=\"Select all\"/></th>\
             <th class=\"sortable\" onclick=\"sortTable('name', this)\">{} <span class=\"sort-ind\">&darr;</span></th>\
             <th class=\"sortable\" onclick=\"sortTable('bytes', this)\">{} <span class=\"sort-ind\"></span></th>\
             <th class=\"sortable\" onclick=\"sortTable('mtime', this)\">{} <span class=\"sort-ind\"></span></th>\
             <th>{}</th>\
           </tr></thead><tbody>{table_rows}</tbody></table>\
         </div>\
         <div id=\"grid-view\" class=\"grid-view\" style=\"display:none\">{grid_cards}</div>\
         <div class=\"table-footer\">{summary}</div>\
         </div>\
         <aside id=\"details-panel\" class=\"details-panel\">\
           <div class=\"details-head\"><span>{}</span><button type=\"button\" class=\"icon-btn\" onclick=\"toggleDetails(false)\" aria-label=\"Close\">&times;</button></div>\
           <div id=\"d-preview\" class=\"details-preview\"><span class=\"muted\" style=\"font-size:.82rem;padding:.75rem;text-align:center\">{}</span></div>\
           <div id=\"d-name\" style=\"font-weight:600;word-break:break-word\"></div>\
           <div class=\"meta-grid\">\
             <span class=\"meta-k\">{}</span><span id=\"d-modified\" class=\"meta-v\">-</span>\
             <span class=\"meta-k\">{}</span><span id=\"d-size\" class=\"meta-v\">-</span>\
             <span class=\"meta-k\">{}</span><span id=\"d-ctype\" class=\"meta-v\">-</span>\
             <span class=\"meta-k\">ETag</span><span id=\"d-etag\" class=\"meta-v\">-</span>\
             <span class=\"meta-k\">ID</span><span id=\"d-id\" class=\"meta-v\">-</span>\
           </div>\
         </aside>\
         </div>\
         <script>\
         (function(){{\
           var p = document.getElementById('details-panel');\
           if (p && localStorage.getItem('mokka_details_open') === '1') p.classList.add('open');\
           setViewMode(localStorage.getItem('mokka_view_mode') || 'list');\
           var dz = document.getElementById('upload-box');\
           var um = document.getElementById('upload-modal');\
           var main = document.getElementById('main-drop-area');\
           var inp = document.getElementById('upload-input');\
           var form = document.getElementById('upload-form');\
           if (dz && um && main && inp && form) {{\
             ['dragenter','dragover'].forEach(function(ev){{\
               main.addEventListener(ev, function(e){{ e.preventDefault(); um.classList.add('open'); dz.classList.add('dragover'); }});\
             }});\
             ['dragleave','drop'].forEach(function(ev){{\
               main.addEventListener(ev, function(e){{ e.preventDefault(); dz.classList.remove('dragover'); }});\
             }});\
             main.addEventListener('drop', function(e){{\
               if (e.dataTransfer && e.dataTransfer.files && e.dataTransfer.files.length > 0) {{\
                 inp.files = e.dataTransfer.files; form.submit();\
               }}\
             }});\
           }}\
         }})();\
         function setViewMode(mode){{\
           var lv = document.getElementById('list-view');\
           var gv = document.getElementById('grid-view');\
           var bl = document.getElementById('btn-view-list');\
           var bg = document.getElementById('btn-view-grid');\
           if (!lv || !gv) return;\
           var isGrid = (mode === 'grid');\
           lv.style.display = isGrid ? 'none' : 'block';\
           gv.style.display = isGrid ? 'grid' : 'none';\
           if (bl) bl.classList.toggle('active', !isGrid);\
           if (bg) bg.classList.toggle('active', isGrid);\
           localStorage.setItem('mokka_view_mode', isGrid ? 'grid' : 'list');\
         }}\
         function toggleNewMenu(e){{\
           if (e) e.stopPropagation();\
           closeCtxMenus();\
           var m = document.getElementById('new-menu');\
           if (m) m.classList.toggle('open');\
         }}\
         function toggleSubmenu(e, btn){{\
           e.stopPropagation();\
           var w = btn.parentElement;\
           var open = w.classList.toggle('open');\
           btn.setAttribute('aria-expanded', open ? 'true' : 'false');\
           if (open) positionSubmenu(w);\
         }}\
         function positionSubmenu(w){{\
           var sub = w.querySelector('.submenu');\
           if (!sub || window.matchMedia('(max-width: 720px)').matches) return;\
           sub.style.top = '';\
           requestAnimationFrame(function(){{\
             var r = sub.getBoundingClientRect();\
             var over = r.bottom - (window.innerHeight - 8);\
             if (over > 0) sub.style.top = 'calc(-.35rem - ' + Math.min(over, r.top - 8) + 'px)';\
           }});\
         }}\
         function openCreateModal(kind, officeExt, officeTitle){{\
           closeCtxMenus();\
           var form = document.getElementById('create-form');\
           var title = document.getElementById('create-title');\
           var inp = document.getElementById('create-name-input');\
           var ext = document.getElementById('create-ext-input');\
           if (ext) ext.value = '';\
           if (kind === 'mktxt') {{ form.action='/actions/mkfile'; title.textContent='{}'; inp.placeholder='notes.txt'; if (ext) ext.value='txt'; }}\
           else if (kind === 'mkmd') {{ form.action='/actions/mkfile'; title.textContent='{}'; inp.placeholder='notes.md'; if (ext) ext.value='md'; }}\
           else if (kind === 'office') {{ form.action='/actions/mkfile'; title.textContent=officeTitle; inp.placeholder='{}.' + officeExt; if (ext) ext.value=officeExt; }}\
           else if (kind === 'mkfile') {{ form.action='/actions/mkfile'; title.textContent='{}'; inp.placeholder='{}'; }}\
           else {{ form.action='/actions/mkdir'; title.textContent='{}'; inp.placeholder='{}'; }}\
           inp.value = '';\
           document.getElementById('create-modal').classList.add('open');\
           inp.focus();\
         }}\
         function openUploadModal(){{ document.getElementById('upload-modal').classList.add('open'); }}\
         function openSpaceModalFromMenu(){{ closeCtxMenus(); openSpaceModal(); }}\
         function closeModals(){{\
           document.getElementById('create-modal').classList.remove('open');\
           document.getElementById('upload-modal').classList.remove('open');\
           var rm = document.getElementById('rename-modal');\
           if (rm) rm.classList.remove('open');\
         }}\
         function openRenameModal(row){{\
           closeCtxMenus();\
           if (!row) return;\
           document.getElementById('ren-src').value = row.dataset.path || '';\
           var inp = document.getElementById('ren-name');\
           inp.value = row.dataset.name || '';\
           document.getElementById('rename-modal').classList.add('open');\
           inp.focus();\
         }}\
         function openDetails(row){{\
           if (!row) return;\
           var d = row.dataset;\
           document.getElementById('d-name').textContent = d.name || '';\
           document.getElementById('d-modified').textContent = d.modified || '-';\
           document.getElementById('d-size').textContent = d.size || '-';\
           document.getElementById('d-ctype').textContent = d.ctype || '-';\
           document.getElementById('d-etag').textContent = d.etag || '-';\
           document.getElementById('d-id').textContent = d.id || '-';\
           var prev = document.getElementById('d-preview');\
           if (d.isImg === 'true') {{\
             prev.innerHTML = '<img src=\"/api/thumbnails/' + encodeURIComponent(d.id) + '?path=' + encodeURIComponent(d.path) + '&etag=' + encodeURIComponent(d.etag) + '\" alt=\"\"/>';\
           }} else {{\
             prev.innerHTML = '<span class=\"muted\" style=\"font-size:.85rem\">' + (d.name || '') + '</span>';\
           }}\
           toggleDetails(true);\
         }}\
         function openTransfer(row, mode){{\
           closeCtxMenus();\
           if (!row) return;\
           var p = row.dataset.path || '';\
           document.getElementById('tr-src').value = p;\
           document.getElementById('tr-src-label').textContent = p;\
           document.getElementById('tr-dst').value = p;\
           document.getElementById('tr-mode').value = mode || 'move';\
           document.getElementById('transfer-box').style.display = 'flex';\
           document.getElementById('tr-dst').focus();\
         }}\
         function pickTransferDest(dir){{\
           var src = document.getElementById('tr-src').value || '';\
           var name = src.split('/').pop() || '';\
           var clean = dir === '/' ? '' : (dir.endsWith('/') ? dir.slice(0, -1) : dir);\
           document.getElementById('tr-dst').value = clean + '/' + name;\
         }}\
         function toggleAllSelect(master){{\
           var lv = document.getElementById('list-view');\
           var scope = (lv && lv.style.display === 'none') ? '#grid-view' : '#list-view';\
           document.querySelectorAll(scope + ' .row-chk').forEach(function(c){{ c.checked = master.checked; }});\
           syncBulkBar();\
         }}\
         function getSelectedCards(){{\
           var lv = document.getElementById('list-view');\
           var scope = (lv && lv.style.display === 'none') ? '#grid-view' : '#list-view';\
           var out = [];\
           document.querySelectorAll(scope + ' .row-chk:checked').forEach(function(c){{\
             var el = c.closest('[data-path]');\
             if (el) out.push(el);\
           }});\
           return out;\
         }}\
         function syncBulkBar(changed){{\
           if (changed) {{\
             var row = changed.closest('[data-path]');\
             if (row) {{\
               document.querySelectorAll('[data-path]').forEach(function(el){{\
                 if (el.dataset.path === row.dataset.path) {{\
                   var c = el.querySelector('.row-chk');\
                   if (c) c.checked = changed.checked;\
                 }}\
               }});\
             }}\
           }}\
           var sel = getSelectedCards();\
           var bar = document.getElementById('bulk-bar');\
           var cnt = document.getElementById('bulk-count');\
           if (cnt) cnt.textContent = sel.length;\
           if (bar) bar.style.display = sel.length > 0 ? 'flex' : 'none';\
           if (sel.length === 0) {{ var bf = document.getElementById('bulk-form'); if (bf) bf.style.display = 'none'; }}\
         }}\
         function fillBulkInputs(){{\
           var sel = getSelectedCards();\
           document.getElementById('bulk-paths').value = sel.map(function(e){{ return e.dataset.path; }}).join('\\n');\
           document.getElementById('bulk-ids').value = sel.map(function(e){{ return e.dataset.id; }}).join('\\n');\
         }}\
         function submitBulk(act){{\
           fillBulkInputs();\
           document.getElementById('bulk-action').value = act;\
           document.getElementById('bulk-form').submit();\
         }}\
         function openBulkTransfer(mode){{\
           fillBulkInputs();\
           document.getElementById('bulk-action').value = mode;\
           var bf = document.getElementById('bulk-form');\
           bf.style.display = 'flex';\
           var dst = document.getElementById('bulk-dst');\
           if (!dst.value) dst.value = '/';\
           dst.focus();\
         }}\
         var sortState = {{ key: 'name', asc: true }};\
         function sortTable(key, th){{\
           var tbody = document.querySelector('#file-table tbody');\
           if (!tbody) return;\
           var rows = Array.prototype.slice.call(tbody.querySelectorAll('tr[data-name]'));\
           if (rows.length === 0) return;\
           sortState.asc = (sortState.key === key) ? !sortState.asc : true;\
           sortState.key = key;\
           var dir = sortState.asc ? 1 : -1;\
           rows.sort(function(a, b){{\
             var da = a.dataset.isDir === '1' ? 1 : 0;\
             var db = b.dataset.isDir === '1' ? 1 : 0;\
             if (da !== db) return db - da;\
             if (key === 'bytes' || key === 'mtime') {{ return (Number(a.dataset[key] || 0) - Number(b.dataset[key] || 0)) * dir; }}\
             return (a.dataset.name || '').localeCompare(b.dataset.name || '', undefined, {{ sensitivity: 'base' }}) * dir;\
           }});\
           rows.forEach(function(r){{ tbody.appendChild(r); }});\
           document.querySelectorAll('#file-table th .sort-ind').forEach(function(s){{ s.textContent = ''; }});\
           var ind = th ? th.querySelector('.sort-ind') : null;\
           if (ind) ind.textContent = sortState.asc ? '\u{2193}' : '\u{2191}';\
         }}\
         </script>",
        txt.new_btn, txt.folder_label, txt.file_label, txt.text_file_label, txt.md_file_label, txt.spaces_section, txt.upload_btn,
        txt.cancel_btn, txt.ok_btn,
        txt.rename_label, txt.cancel_btn, txt.ok_btn,
        txt.upload_btn, txt.drop_hint, txt.cancel_btn, txt.upload_btn,
        txt.selected_label, txt.add_favorite, txt.move_label, txt.copy_label, txt.delete_btn, txt.bulk_dest_placeholder, txt.apply_btn,
        txt.move_label, txt.copy_label, txt.dest_placeholder, txt.apply_btn,
        txt.col_name, txt.col_size, txt.col_modified, txt.col_actions,
        txt.details_title, txt.select_file_hint, txt.last_modified_label, txt.col_size, txt.content_type_label,
        txt.text_file_label, txt.md_file_label, txt.office_name_placeholder, txt.create_file_btn, txt.new_file_placeholder, txt.create_folder_btn, txt.new_folder_placeholder,
    );

    let active_nav = if is_favorites_view { "favorites" } else { "files" };
    shell_page(
        if is_favorites_view { txt.favorites_label } else { txt.files_title },
        Some(me), spaces, lang, active_nav, &body,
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

pub fn render_admin_html(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    users: &[UserAccount],
    groups: &[GroupInfo],
) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let mut user_rows = String::new();
    for u in users {
        let uid = html_escape(&u.id);
        user_rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td><div class=\"row-actions\">\
             <form method=\"post\" action=\"/admin/users/{uid}/update\" style=\"display:flex;gap:.35rem;margin:0\">\
             <select name=\"role\"><option value=\"user\" {}>user</option><option value=\"admin\" {}>admin</option></select>\
             <select name=\"active\"><option value=\"true\" {}>{}</option><option value=\"false\" {}>{}</option></select>\
             <select name=\"lang\"><option value=\"en\" {}>en</option><option value=\"de\" {}>de</option></select>\
             <button class=\"btn-outline\" style=\"padding:.3rem .65rem;font-size:.78rem\" type=\"submit\">{}</button></form>\
             <form method=\"post\" action=\"/admin/users/{uid}/password\" style=\"display:flex;gap:.35rem;margin:0\">\
             <input type=\"password\" name=\"password\" placeholder=\"{}\" required/>\
             <button class=\"btn-outline\" style=\"padding:.3rem .65rem;font-size:.78rem\" type=\"submit\">{}</button></form></div></td></tr>",
            html_escape(&u.username), u.role.as_str(), if u.active { txt.active } else { txt.disabled }, html_escape(&u.lang),
            if u.role.as_str() == "user" { "selected" } else { "" }, if u.role.as_str() == "admin" { "selected" } else { "" },
            if u.active { "selected" } else { "" }, txt.active, if !u.active { "selected" } else { "" }, txt.disabled,
            if u.lang == "en" { "selected" } else { "" }, if u.lang == "de" { "selected" } else { "" },
            txt.save_btn, txt.new_pw_placeholder, txt.set_pw_btn,
        ));
    }

    let mut group_rows = String::new();
    for g in groups {
        let gid = html_escape(&g.id);
        group_rows.push_str(&format!(
            "<tr><td>{}</td><td class=\"muted\">{}</td><td><div class=\"row-actions\">\
             <form method=\"post\" action=\"/admin/groups/{gid}/members\" style=\"display:flex;gap:.35rem;margin:0\">\
             <input name=\"user_id\" placeholder=\"{}\" required/><button class=\"btn-outline\" style=\"padding:.3rem .65rem;font-size:.78rem\" type=\"submit\">{}</button></form>\
             <form method=\"post\" action=\"/admin/groups/{gid}/members/remove\" style=\"display:flex;gap:.35rem;margin:0\">\
             <input name=\"user_id\" placeholder=\"{}\" required/><button class=\"btn-danger\" type=\"submit\">{}</button></form></div></td></tr>",
            html_escape(&g.name), html_escape(&g.members.join(", ")),
            txt.user_id_placeholder, txt.add_member_btn, txt.user_id_placeholder, txt.remove_member_btn
        ));
    }

    let body = format!(
        "<h2>{}</h2>\
        <form method=\"post\" action=\"/admin/users\" class=\"inline-panel\">\
          <input name=\"username\" placeholder=\"{}\" required/>\
          <input type=\"password\" name=\"password\" placeholder=\"{}\" required/>\
          <select name=\"role\"><option value=\"user\">user</option><option value=\"admin\">admin</option></select>\
          <select name=\"lang\"><option value=\"en\">en</option><option value=\"de\">de</option></select>\
          <button class=\"btn-primary\" type=\"submit\">{}</button>\
        </form>\
        <table><thead><tr><th>{}</th><th>{}</th><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>{user_rows}</tbody></table>\
        <h2 style=\"margin-top:1.75rem\">{}</h2>\
        <form method=\"post\" action=\"/admin/groups\" class=\"inline-panel\">\
          <input name=\"name\" placeholder=\"{}\" required/><button class=\"btn-primary\" type=\"submit\">{}</button>\
        </form>\
        <table><thead><tr><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>{group_rows}</tbody></table>",
        txt.user_mgmt, txt.username, txt.password, txt.create_user_btn,
        txt.col_name, txt.col_role, txt.col_status, txt.col_lang, txt.col_actions,
        txt.group_mgmt, txt.group_name_placeholder, txt.create_group_btn,
        txt.col_group, txt.col_members, txt.col_actions
    );
    shell_page(txt.admin_title, Some(me), spaces, lang, "admin", &body)
}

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
    res: &SearchResponse,
) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let q_esc = html_escape(query);
    let mut rows = String::new();
    for hit in &res.hits {
        let name_esc = html_escape(&hit.name);
        let path_esc = html_escape(&hit.path);
        rows.push_str(&format!(
            "<tr><td><a href=\"/api/download?path={}\">{name_esc}</a></td><td class=\"muted\">{path_esc}</td><td class=\"nowrap\">{}</td></tr>",
            urlencoding::encode(&hit.path), format_size(hit.size)
        ));
    }
    if rows.is_empty() {
        rows.push_str(&format!("<tr><td colspan=\"3\" class=\"muted\">{}</td></tr>", txt.no_results));
    }
    let body = format!(
        "<p><a class=\"chip-action\" href=\"/\">&larr; {}</a></p>\
        <h2>{} &ldquo;{q_esc}&rdquo; ({})</h2>\
        <table><thead><tr><th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>{rows}</tbody></table>",
        txt.back_to_browser, txt.search_results_for, res.total, txt.col_name, txt.col_path, txt.col_size
    );
    shell_page(txt.search_title, Some(me), spaces, lang, "files", &body)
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
        _ => return String::new(),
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
         <script>history.replaceState(null,'',location.pathname);</script>"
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

pub fn render_settings_html(me: &MeInfo, spaces: &[SpaceInfo], public_boiler_url: &str) -> String {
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

    let about = settings_card(
        txt.about_title,
        "Mokka Barista",
        &format!(
            "<dl class=\"kv\"><dt>{}</dt><dd>Web UI (crema) v{}</dd><dt>{}</dt><dd>@{}</dd></dl>",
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

    let body = format!(
        "<div class=\"page-wrap\">\
           <div class=\"page-head\"><h1>{}</h1><p class=\"muted\">{}</p></div>\
           {appearance}{language}{file_list}{connect}{about}\
         </div>{script}",
        txt.settings_title, txt.settings_subtitle,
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
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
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
        let html = render_directory_html(&me, &[], "/", &entries, &favs);
        let dir_pos = html.find("z_folder").unwrap();
        let file_pos = html.find("a_file.txt").unwrap();
        assert!(dir_pos < file_pos);
        assert!(html.contains("#F59F00"));
        assert!(html.contains("sortTable('bytes'"));
        assert!(html.contains("sortTable('mtime'"));
        assert!(html.contains("setViewMode('grid')"));
        assert!(html.contains("ctx-menu"));
        assert!(html.contains(".join('\\n')"));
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
        let html = render_directory_html(&me, &spaces, "/spaces/sp-uuid-123/bilder", &[], &HashSet::new());
        assert!(html.contains("Marketing</a> / bilder"));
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
}
