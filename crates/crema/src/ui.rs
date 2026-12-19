use std::collections::HashSet;

use mokkabarista_core::{
    model::{GroupInfo, ShareEntry, ShareTargetKind, SpaceInfo, UserAccount},
    wopi::{WopiSessionResponse, is_supported_office_file},
};

use crate::{
    MeInfo, SearchResponse, ShareTargets, SharedItem,
    dav_client::DavEntry,
    i18n::{Lang, t},
};

const THEME_CSS: &str = r#"
:root, [data-mode="light"] {
  --oc-teal: #143642;
  --oc-teal-hover: #1B4756;
  --oc-accent: #143642;
  --oc-link: #143642;
  --oc-sidebar: #F2F4F7;
  --oc-surface: #FFFFFF;
  --oc-surface-2: #F7F8FA;
  --oc-text: #1B242B;
  --oc-muted: #66737F;
  --oc-border: #E2E7EC;
  --oc-danger: #C92A2A;
  --oc-folder-stroke: #143642;
  --oc-folder-fill: #D8E6EA;
  --oc-file-fill: #EEF2F9;
  --oc-file-corner: #DBE4FF;
  --oc-file-stroke: #3B5BDB;
  --font: 'Inter', 'Roboto', system-ui, -apple-system, sans-serif;
}
[data-mode="dark"] {
  --oc-teal: #0F262F;
  --oc-teal-hover: #173845;
  --oc-accent: #225B70;
  --oc-link: #74C0FC;
  --oc-sidebar: #161A20;
  --oc-surface: #1E232B;
  --oc-surface-2: #262C36;
  --oc-text: #E9EEF4;
  --oc-muted: #A5B1BD;
  --oc-border: #323A47;
  --oc-danger: #FF8787;
  --oc-folder-stroke: #74C0FC;
  --oc-folder-fill: rgba(116,192,252,0.22);
  --oc-file-fill: #262C36;
  --oc-file-corner: #364154;
  --oc-file-stroke: #91A7FF;
}

* { box-sizing: border-box; }
body {
  margin: 0;
  font-family: var(--font);
  background: var(--oc-teal);
  color: var(--oc-text);
  min-height: 100vh;
  display: flex;
  flex-direction: column;
}
a { color: var(--oc-link); text-decoration: none; }
a:hover { text-decoration: underline; }

.top-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 1rem;
  padding: .65rem 1.25rem;
  background: var(--oc-teal);
  color: #FFFFFF;
  flex-wrap: wrap;
}
.brand {
  display: flex;
  align-items: center;
  gap: .65rem;
  font-weight: 700;
  font-size: 1.08rem;
  color: #D6D1F5;
}
.brand a { color: #FFFFFF; display: inline-flex; align-items: center; gap: .55rem; }
.brand a:hover { text-decoration: none; }

.search-pill {
  display: flex;
  align-items: center;
  background: #FFFFFF;
  border-radius: 9999px;
  padding: .25rem .4rem .25rem 1rem;
  gap: .4rem;
  flex: 1;
  max-width: 480px;
}
.search-pill input {
  border: none;
  background: transparent;
  color: #1B242B;
  outline: none;
  flex: 1;
  min-width: 120px;
  font-size: .9rem;
  padding: .3rem 0;
}
.search-btn {
  border: none;
  background: transparent;
  color: #143642;
  cursor: pointer;
  padding: .3rem .65rem;
  font-weight: 600;
  font-size: .85rem;
}

.top-actions { display: flex; align-items: center; gap: .6rem; }
.avatar {
  width: 34px;
  height: 34px;
  border-radius: 9999px;
  background: #FFFFFF;
  color: #143642;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-weight: 700;
  font-size: .8rem;
  border: none;
  cursor: pointer;
  padding: 0;
  overflow: hidden;
}
.avatar img { width: 100%; height: 100%; object-fit: cover; }
.top-link {
  color: #E2ECF0;
  font-size: .85rem;
  font-weight: 500;
  padding: .3rem .6rem;
  border-radius: 8px;
}
.top-link:hover { background: rgba(255,255,255,.12); text-decoration: none; }

.workspace-frame {
  flex: 1;
  display: flex;
  margin: 0 .6rem .6rem .6rem;
  background: var(--oc-sidebar);
  border-radius: 16px;
  overflow: hidden;
  min-height: calc(100vh - 64px);
}
.sidebar {
  width: 220px;
  background: var(--oc-sidebar);
  padding: 1.1rem .75rem;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  flex-shrink: 0;
}
.nav-list { display: flex; flex-direction: column; gap: .3rem; }
.nav-item {
  display: flex;
  align-items: center;
  gap: .65rem;
  padding: .58rem .85rem;
  border-radius: 10px;
  color: var(--oc-text);
  font-size: .92rem;
  font-weight: 500;
}
.nav-item.active {
  background: var(--oc-surface);
  font-weight: 600;
  box-shadow: 0 1px 2px rgba(0,0,0,.06);
}
.nav-item:hover { background: var(--oc-surface-2); text-decoration: none; }
.nav-sep { border: none; border-top: 1px solid var(--oc-border); margin: .45rem .35rem; }
.sidebar-footer { font-size: .75rem; color: var(--oc-muted); padding: .5rem .75rem; }

.main-panel {
  flex: 1;
  background: var(--oc-surface);
  border-radius: 16px;
  margin: .45rem .45rem .45rem 0;
  padding: 1.25rem 1.5rem;
  min-width: 0;
  box-shadow: 0 1px 3px rgba(0,0,0,.05);
}

.breadcrumbs {
  font-size: 1rem;
  font-weight: 600;
  color: var(--oc-text);
  margin-bottom: .9rem;
  display: flex;
  align-items: center;
  gap: .4rem;
}
.action-bar {
  display: flex;
  align-items: center;
  gap: .75rem;
  flex-wrap: wrap;
  margin-bottom: 1.1rem;
}
.btn-primary {
  display: inline-flex;
  align-items: center;
  gap: .4rem;
  padding: .5rem 1rem;
  border-radius: 8px;
  border: 1px solid var(--oc-accent);
  background: var(--oc-accent);
  color: #FFFFFF;
  font-size: .88rem;
  font-weight: 600;
  cursor: pointer;
}
.btn-primary:hover { background: var(--oc-teal-hover); }
.btn-outline {
  display: inline-flex;
  align-items: center;
  gap: .4rem;
  padding: .5rem 1rem;
  border-radius: 8px;
  border: 1px solid var(--oc-border);
  background: var(--oc-surface);
  color: var(--oc-text);
  font-size: .88rem;
  font-weight: 500;
  cursor: pointer;
}
.btn-outline:hover, .btn-outline.active { background: var(--oc-surface-2); border-color: var(--oc-accent); }
.btn-danger {
  padding: .3rem .65rem;
  border-radius: 6px;
  border: 1px solid var(--oc-danger);
  background: var(--oc-surface);
  color: var(--oc-danger);
  font-size: .78rem;
  cursor: pointer;
}
.btn-danger:hover { background: rgba(201,42,42,.12); }

.view-seg {
  display: inline-flex;
  border: 1px solid var(--oc-border);
  border-radius: 8px;
  overflow: hidden;
}
.view-seg button {
  display: inline-flex; align-items: center; justify-content: center;
  padding: .42rem .6rem; border: none; background: var(--oc-surface);
  color: var(--oc-muted); cursor: pointer;
}
.view-seg button.active { background: var(--oc-accent); color: #FFFFFF; }

.inline-panel {
  display: flex;
  gap: .6rem;
  flex-wrap: wrap;
  align-items: center;
  padding: .75rem 1rem;
  background: var(--oc-surface-2);
  border: 1px solid var(--oc-border);
  border-radius: 10px;
  margin-bottom: 1rem;
}
.drop-zone {
  border: 2px dashed var(--oc-border);
  border-radius: 10px;
  padding: 1rem 1.25rem;
  background: var(--oc-surface-2);
  margin-bottom: 1rem;
  transition: border-color .15s ease, background .15s ease;
}
.drop-zone.dragover { border-color: var(--oc-teal); background: rgba(20,54,66,.08); }

.menu-wrap { position: relative; display: inline-block; }
.dropdown-menu {
  position: absolute;
  top: calc(100% + 6px);
  left: 0;
  min-width: 195px;
  max-width: calc(100vw - 1.5rem);
  background: var(--oc-surface);
  border: 1px solid var(--oc-border);
  border-radius: 10px;
  box-shadow: 0 8px 24px rgba(0,0,0,.18);
  padding: .35rem;
  display: none;
  flex-direction: column;
  gap: .2rem;
  z-index: 40;
}
.dropdown-menu.open { display: flex; }
.dropdown-menu.profile-menu, .dropdown-menu.ctx-menu { right: 0; left: auto; min-width: 195px; }
.menu-item {
  display: flex;
  align-items: center;
  gap: .6rem;
  padding: .48rem .75rem;
  border: none;
  background: transparent;
  color: var(--oc-text);
  border-radius: 7px;
  font-size: .86rem;
  cursor: pointer;
  text-align: left;
  width: 100%;
  text-decoration: none;
}
.menu-item:hover { background: var(--oc-surface-2); text-decoration: none; }

.modal-backdrop {
  position: fixed;
  inset: 0;
  background: rgba(20,54,66,.45);
  display: none;
  align-items: center;
  justify-content: center;
  z-index: 60;
  padding: 1rem;
}
.modal-backdrop.open { display: flex; }
.modal-card {
  width: 100%;
  max-width: 440px;
  background: var(--oc-surface);
  border-radius: 14px;
  padding: 1.35rem 1.5rem;
  box-shadow: 0 12px 32px rgba(0,0,0,.22);
}
.modal-actions { display: flex; justify-content: flex-end; gap: .6rem; margin-top: 1rem; }

input[type="text"], input[type="password"], input[type="file"], select, .oc-input {
  padding: .45rem .75rem;
  border-radius: 8px;
  border: 1px solid var(--oc-border);
  background: var(--oc-surface);
  color: var(--oc-text);
  font-size: .86rem;
}

table { width: 100%; border-collapse: collapse; }
th {
  text-align: left;
  font-size: .82rem;
  font-weight: 500;
  color: var(--oc-muted);
  padding: .6rem .75rem;
  border-bottom: 1px solid var(--oc-border);
}
th.sortable { cursor: pointer; user-select: none; }
th.sortable:hover { color: var(--oc-link); }
td {
  padding: .62rem .75rem;
  border-bottom: 1px solid var(--oc-border);
  vertical-align: middle;
  font-size: .9rem;
}
tr:hover td { background: var(--oc-surface-2); }
.name-cell { display: flex; align-items: center; gap: .55rem; }
.thumb-sm { width: 26px; height: 26px; object-fit: cover; border-radius: 4px; flex-shrink: 0; }
.row-actions { display: flex; align-items: center; gap: .15rem; flex-wrap: nowrap; }
.nowrap { white-space: nowrap; }
.chip-action {
  display: inline-flex;
  align-items: center;
  padding: .25rem .6rem;
  border-radius: 6px;
  border: 1px solid var(--oc-border);
  background: var(--oc-surface);
  color: var(--oc-text);
  font-size: .78rem;
}
.chip-action:hover { background: var(--oc-surface-2); text-decoration: none; }
.icon-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border-radius: 6px;
  border: 1px solid transparent;
  background: transparent;
  color: var(--oc-text);
  cursor: pointer;
  padding: 0;
}
.icon-btn:hover { background: var(--oc-surface-2); border-color: var(--oc-border); text-decoration: none; }
.icon-btn.danger:hover { background: #FFF5F5; border-color: #FECACA; color: var(--oc-danger); }

.grid-view {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(175px, 1fr));
  gap: .85rem;
}
.grid-card {
  border: 1px solid var(--oc-border);
  border-radius: 10px;
  background: var(--oc-surface);
  display: flex;
  flex-direction: column;
}
.grid-preview {
  height: 118px;
  background: var(--oc-surface-2);
  border-bottom: 1px solid var(--oc-border);
  border-radius: 10px 10px 0 0;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
}
.grid-preview img { width: 100%; height: 100%; object-fit: cover; }
.grid-body { padding: .6rem .75rem; display: flex; flex-direction: column; gap: .35rem; }
.grid-title { font-size: .88rem; font-weight: 500; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
.grid-meta { display: flex; align-items: center; justify-content: space-between; font-size: .76rem; color: var(--oc-muted); }

.table-footer { text-align: center; color: var(--oc-muted); font-size: .8rem; padding: 1.1rem 0 .25rem; }

.details-panel {
  width: 300px;
  background: var(--oc-surface);
  border-left: 1px solid var(--oc-border);
  border-radius: 16px;
  margin: .45rem .45rem .45rem 0;
  padding: 1.1rem 1.2rem;
  display: none;
  flex-direction: column;
  gap: .9rem;
  flex-shrink: 0;
  box-shadow: 0 1px 3px rgba(0,0,0,.05);
}
.details-panel.open { display: flex; }
.details-head { display: flex; align-items: center; justify-content: space-between; font-weight: 600; font-size: 1rem; }
.details-preview {
  height: 150px;
  background: var(--oc-surface-2);
  border-radius: 10px;
  display: flex;
  align-items: center;
  justify-content: center;
  overflow: hidden;
}
.details-preview img { max-width: 100%; max-height: 100%; object-fit: contain; }
.meta-grid { display: grid; grid-template-columns: 110px 1fr; gap: .5rem .65rem; font-size: .82rem; }
.meta-k { color: var(--oc-muted); }
.meta-v { color: var(--oc-text); word-break: break-all; font-weight: 500; }

.editor-wrap { position: relative; border: 1px solid var(--oc-border); border-radius: 10px; background: var(--oc-surface); overflow: hidden; }
.editor-textarea {
  width: 100%; min-height: 62vh; padding: 1rem; border: none; outline: none; resize: vertical;
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: .92rem; line-height: 1.55; background: transparent; color: var(--oc-text);
}
.md-syntax-box { position: relative; min-height: 62vh; background: var(--oc-surface); }
.md-syntax-hl, .md-syntax-ta {
  margin: 0; padding: 1rem;
  font-family: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace;
  font-size: .92rem; line-height: 1.55; white-space: pre-wrap; word-wrap: break-word; tab-size: 2;
}
.md-syntax-hl { position: absolute; inset: 0; pointer-events: none; color: var(--oc-text); overflow: auto; }
.md-syntax-ta {
  position: relative; width: 100%; min-height: 62vh; border: none; outline: none; resize: vertical;
  background: transparent; color: transparent; caret-color: var(--oc-text);
}
.hl-h { color: #3B5BDB; font-weight: 700; }
.hl-b { color: #D9480F; font-weight: 700; }
.hl-i { color: #0CA678; font-style: italic; }
.hl-c { color: #AE3EC9; background: rgba(174,62,201,.08); border-radius: 3px; }
.hl-l { color: #1971C2; text-decoration: underline; }
.wysiwyg-bar { display: flex; gap: .4rem; flex-wrap: wrap; padding: .5rem .75rem; border-bottom: 1px solid var(--oc-border); background: var(--oc-surface-2); }
.wysiwyg-area { min-height: 58vh; padding: 1rem 1.25rem; outline: none; line-height: 1.6; }

.muted { color: var(--oc-muted); }
.err { color: var(--oc-danger); font-weight: 500; }
.login-card { max-width: 400px; margin: 4rem auto; background: var(--oc-surface); border-radius: 16px; padding: 1.75rem; box-shadow: 0 4px 16px rgba(0,0,0,.15); }
iframe { width: 100%; height: 78vh; border: 1px solid var(--oc-border); border-radius: 10px; background: #fff; }

@media (max-width: 760px) {
  .sidebar { display: none; }
  .main-panel { margin: .45rem; }
}
"#;

pub const LOGO_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64" width="28" height="28" role="img" aria-label="Mokka Barista Logo">
  <rect x="4" y="4" width="56" height="56" rx="14" fill="#FFFFFF" fill-opacity="0.14"/>
  <path d="M18 28h22v12a11 11 0 0 1-22 0V28z" fill="#FFFFFF"/>
  <path d="M40 31h4a5 5 0 0 1 0 10h-4" fill="none" stroke="#FFFFFF" stroke-width="4" stroke-linecap="round"/>
  <path d="M23 17c0-3 3-4 3-7M31 17c0-3 3-4 3-7" fill="none" stroke="#D6D1F5" stroke-width="3" stroke-linecap="round"/>
  <rect x="16" y="51" width="28" height="3.5" rx="1.75" fill="#D6D1F5"/>
</svg>"##;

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
const SIDEBAR_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="2"/><line x1="15" y1="3" x2="15" y2="21"/></svg>"##;
const CODE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>"##;
const WYSIWYG_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M1 12s4-8 11-8 11 8 11 8-4 8-11 8-11-8-11-8z"/><circle cx="12" cy="12" r="3"/></svg>"##;
const MORE_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="currentColor" aria-hidden="true"><circle cx="12" cy="5" r="1.8"/><circle cx="12" cy="12" r="1.8"/><circle cx="12" cy="19" r="1.8"/></svg>"##;
const LIST_ICON_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><line x1="8" y1="6" x2="21" y2="6"/><line x1="8" y1="12" x2="21" y2="12"/><line x1="8" y1="18" x2="21" y2="18"/><line x1="3" y1="6" x2="3.01" y2="6"/><line x1="3" y1="12" x2="3.01" y2="12"/><line x1="3" y1="18" x2="3.01" y2="18"/></svg>"##;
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
        format!(
            "<div class=\"menu-wrap\">\
               <button type=\"button\" class=\"avatar\" onclick=\"toggleProfileMenu(event)\" title=\"{}\" aria-label=\"{}\">{avatar_inner}</button>\
               <div id=\"profile-menu\" class=\"dropdown-menu profile-menu\">\
                 <div style=\"padding:.45rem .75rem;border-bottom:1px solid var(--oc-border)\">\
                   <div style=\"font-weight:600;font-size:.9rem\">{}</div>\
                   <div class=\"muted\" style=\"font-size:.78rem\">@{}</div>\
                 </div>\
                 <a class=\"menu-item\" href=\"/profile\">{}</a>\
                 <a class=\"menu-item\" href=\"/settings\">{}</a>\
                 <form method=\"post\" action=\"/logout\" style=\"margin:0\">\
                   <button class=\"menu-item\" style=\"color:var(--oc-danger)\" type=\"submit\">{}</button>\
                 </form>\
               </div>\
             </div>",
            html_escape(disp), txt.profile_title, html_escape(disp), html_escape(&m.username),
            txt.profile_title, txt.settings_title, txt.logout_btn,
        )
    } else {
        "<a class=\"top-link\" href=\"/login?lang=en\">EN</a><a class=\"top-link\" href=\"/login?lang=de\">DE</a>".to_string()
    };
    let admin_nav = if me.map(|m| m.role == "admin").unwrap_or(false) {
        let act = if active_nav == "admin" { "active" } else { "" };
        format!("<hr class=\"nav-sep\"/><a class=\"nav-item {act}\" href=\"/admin\">{}</a>", txt.admin_link)
    } else {
        String::new()
    };
    let details_top_btn = if me.is_some() {
        format!(
            "<button type=\"button\" class=\"top-link\" style=\"background:none;border:none;cursor:pointer;display:inline-flex;align-items:center\" onclick=\"toggleDetails()\" title=\"{}\" aria-label=\"{}\">{SIDEBAR_ICON_SVG}</button>",
            txt.details_title, txt.details_title
        )
    } else {
        String::new()
    };
    let main_shell = if me.is_some() {
        let files_act = if active_nav == "files" { "active" } else { "" };
        let fav_act = if active_nav == "favorites" { "active" } else { "" };
        let shared_act = if active_nav == "shared" { "active" } else { "" };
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
            "<div class=\"workspace-frame\">\
               <aside class=\"sidebar\">\
                 <nav class=\"nav-list\">\
                   <a class=\"nav-item {files_act}\" href=\"/\">{FOLDER_ICON_SVG}<span>{}</span></a>\
                   <a class=\"nav-item {fav_act}\" href=\"/favorites\">{STAR_ICON_SVG}<span>{}</span></a>\
                   <a class=\"nav-item {shared_act}\" href=\"/shared\">{SHARE_ICON_SVG}<span>{}</span></a>\
                   <hr class=\"nav-sep\"/>\
                   <div style=\"padding:.35rem .6rem .2rem;font-size:.75rem;color:var(--oc-muted);font-weight:600;text-transform:uppercase\">\
                     <span>{}</span>\
                   </div>\
                   {spaces_nav}\
                   {admin_nav}\
                 </nav>\
                 <div class=\"sidebar-footer\">Mokka Barista Web UI<br/>v{version}</div>\
               </aside>\
               <main class=\"main-panel\">{body_html}</main>\
             </div>\
             <div id=\"space-modal\" class=\"modal-backdrop\" onclick=\"if(event.target===this)this.classList.remove('open')\">\
               <div class=\"modal-card\">\
                 <h3 style=\"margin-top:0\">{}</h3>\
                 <form method=\"post\" action=\"/actions/spaces\" style=\"display:flex;flex-direction:column;gap:.75rem\">\
                   <input type=\"text\" name=\"name\" placeholder=\"{}\" required/>\
                   <label style=\"display:flex;align-items:center;gap:.6rem;font-size:.86rem\">\
                     <span>{}</span>\
                     <input type=\"color\" name=\"color\" value=\"#3B5BDB\" style=\"width:44px;height:32px;padding:2px;border:1px solid var(--oc-border);border-radius:6px\"/>\
                   </label>\
                   <div class=\"modal-actions\">\
                     <button type=\"button\" class=\"btn-outline\" onclick=\"document.getElementById('space-modal').classList.remove('open')\">{}</button>\
                     <button type=\"submit\" class=\"btn-primary\">{}</button>\
                   </div>\
                 </form>\
               </div>\
             </div>",
            txt.personal_space, txt.favorites_label, txt.shares_btn, txt.spaces_section, txt.new_space_btn, txt.space_name_placeholder,
            txt.space_color_label, txt.cancel_btn, txt.ok_btn,
        )
    } else {
        format!("<main style=\"padding:1rem\">{body_html}</main>")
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
  document.querySelectorAll('.dropdown-menu.open').forEach(function(el){ el.classList.remove('open'); });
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
        <link rel=\"icon\" type=\"image/svg+xml\" href=\"/favicon.svg\"/>\
        <title>{title_esc} — Mokka Barista</title><style>{THEME_CSS}</style><script>{theme_js}</script></head>\
        <body>\
          <header class=\"top-bar\">\
            <div class=\"brand\"><a href=\"/\">{LOGO_SVG}<span>Mokka Barista</span></a></div>\
            <form class=\"search-pill\" method=\"get\" action=\"/\">\
              <input name=\"q\" placeholder=\"{}\" aria-label=\"{}\"/>\
              <button class=\"search-btn\" type=\"submit\">{}</button>\
            </form>\
            <div class=\"top-actions\">\
              {details_top_btn}{profile_menu_html}\
            </div>\
          </header>\
          {main_shell}\
        </body></html>",
        txt.html_lang, txt.search_placeholder, txt.search_btn, txt.search_btn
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
         function openCreateModal(kind){{\
           closeCtxMenus();\
           var form = document.getElementById('create-form');\
           var title = document.getElementById('create-title');\
           var inp = document.getElementById('create-name-input');\
           var ext = document.getElementById('create-ext-input');\
           if (ext) ext.value = '';\
           if (kind === 'mktxt') {{ form.action='/actions/mkfile'; title.textContent='{}'; inp.placeholder='notes.txt'; if (ext) ext.value='txt'; }}\
           else if (kind === 'mkmd') {{ form.action='/actions/mkfile'; title.textContent='{}'; inp.placeholder='notes.md'; if (ext) ext.value='md'; }}\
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
        txt.text_file_label, txt.md_file_label, txt.create_file_btn, txt.new_file_placeholder, txt.create_folder_btn, txt.new_folder_placeholder,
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

pub fn render_collabora_html(
    me: &MeInfo,
    spaces: &[SpaceInfo],
    node_id: &str,
    path: &str,
    sess: &WopiSessionResponse,
) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let path_esc = html_escape(path);
    let nid_esc = html_escape(node_id);
    let action_esc = html_escape(&sess.action_url);
    let token_esc = html_escape(&sess.access_token);
    let body = format!(
        "<div style=\"display:flex;align-items:flex-start;gap:1rem\">\
        <div style=\"flex:1;min-width:0\">\
        <div class=\"action-bar\"><div><a class=\"chip-action\" href=\"/\">&larr; {}</a> &nbsp; {} <strong>{path_esc}</strong></div></div>\
        <form id=\"wopi-form\" method=\"post\" action=\"{action_esc}\" target=\"collabora-frame\">\
          <input type=\"hidden\" name=\"access_token\" value=\"{token_esc}\"/>\
          <input type=\"hidden\" name=\"access_token_ttl\" value=\"{}\"/>\
        </form>\
        <iframe name=\"collabora-frame\" allowfullscreen></iframe>\
        </div>\
        <aside id=\"details-panel\" class=\"details-panel\">\
          <div class=\"details-head\"><span>{}</span><button type=\"button\" class=\"icon-btn\" onclick=\"toggleDetails(false)\" aria-label=\"Close\">&times;</button></div>\
          <div style=\"font-weight:600;word-break:break-word\">{path_esc}</div>\
          <div class=\"meta-grid\"><span class=\"meta-k\">ID</span><span class=\"meta-v\">{nid_esc}</span></div>\
        </aside>\
        </div>\
        <script>document.getElementById('wopi-form').submit();(function(){{var p=document.getElementById('details-panel');if(p&&localStorage.getItem('mokka_details_open')==='1')p.classList.add('open');}})();</script>",
        txt.back_btn, txt.editing_label, sess.access_token_ttl, txt.details_title
    );
    shell_page("Collabora", Some(me), spaces, lang, "files", &body)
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

pub fn render_profile_html(me: &MeInfo, spaces: &[SpaceInfo]) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let disp = if me.display_name.trim().is_empty() { &me.username } else { &me.display_name };
    let avatar_preview = if me.has_avatar {
        format!("<img src=\"/api/avatar/{}\" alt=\"\" style=\"width:64px;height:64px;border-radius:9999px;object-fit:cover\"/>", urlencoding::encode(&me.user_id))
    } else {
        let init: String = me.username.chars().take(2).collect::<String>().to_ascii_uppercase();
        format!("<span class=\"avatar\" style=\"width:64px;height:64px;font-size:1.25rem;border:1px solid var(--oc-border)\">{}</span>", html_escape(&init))
    };
    let body = format!(
        "<p><a class=\"chip-action\" href=\"/\">&larr; {}</a></p>\
        <h2>{}</h2>\
        <div class=\"inline-panel\" style=\"gap:1rem\">{avatar_preview}<div><div style=\"font-weight:600\">{}</div><div class=\"muted\">@{}</div></div></div>\
        <h3>{}</h3>\
        <form method=\"post\" action=\"/profile/name\" class=\"inline-panel\"><input name=\"display_name\" value=\"{}\" required/><button class=\"btn-primary\" type=\"submit\">{}</button></form>\
        <h3>{}</h3>\
        <form method=\"post\" action=\"/profile/password\" class=\"inline-panel\"><input type=\"password\" name=\"current_password\" placeholder=\"{}\" required/><input type=\"password\" name=\"new_password\" placeholder=\"{}\" required/><button class=\"btn-primary\" type=\"submit\">{}</button></form>\
        <h3>{}</h3>\
        <form method=\"post\" action=\"/profile/avatar\" enctype=\"multipart/form-data\" class=\"inline-panel\"><input type=\"file\" name=\"avatar\" accept=\"image/*\" required/><button class=\"btn-primary\" type=\"submit\">{}</button></form>",
        txt.back_to_browser, txt.profile_title, html_escape(disp), html_escape(&me.username),
        txt.display_name_label, html_escape(disp), txt.save_btn,
        txt.change_pw_title, txt.current_pw_placeholder, txt.new_pw_placeholder, txt.save_btn,
        txt.avatar_title, txt.upload_avatar_btn,
    );
    shell_page(txt.profile_title, Some(me), spaces, lang, "", &body)
}

pub fn render_settings_html(me: &MeInfo, spaces: &[SpaceInfo]) -> String {
    let lang = Lang::from_code(&me.lang);
    let txt = t(lang);
    let en_sel = if lang == Lang::En { "selected" } else { "" };
    let de_sel = if lang == Lang::De { "selected" } else { "" };
    let body = format!(
        "<p><a class=\"chip-action\" href=\"/\">&larr; {}</a></p>\
        <h2>{}</h2>\
        <h3>{}</h3>\
        <form method=\"post\" action=\"/actions/lang\" class=\"inline-panel\"><select name=\"lang\"><option value=\"en\" {en_sel}>English (en)</option><option value=\"de\" {de_sel}>Deutsch (de)</option></select><button class=\"btn-primary\" type=\"submit\">{}</button></form>\
        <h3>{}</h3>\
        <div class=\"inline-panel\"><select id=\"theme-pref-select\" onchange=\"applyThemePref(this.value)\"><option value=\"auto\">{}</option><option value=\"light\">{}</option><option value=\"dark\">{}</option></select></div>\
        <script>(function(){{var s=document.getElementById('theme-pref-select');if(s)s.value=localStorage.getItem('mokka_theme_pref')||'auto';}})();</script>",
        txt.back_to_browser, txt.settings_title, txt.col_lang, txt.save_btn,
        txt.theme_label, txt.theme_auto, txt.theme_light, txt.theme_dark,
    );
    shell_page(txt.settings_title, Some(me), spaces, lang, "", &body)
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
