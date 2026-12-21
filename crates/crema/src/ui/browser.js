(function(){
'use strict';
var C = window.MB || {};
var T = C.texts || {};
var TUS = '1.0.0';
var CHUNK = 8 * 1024 * 1024;
var PARALLEL = 3;

function tr(k, v){ var s = T[k] || k; if (v) { for (var n in v) s = s.split('{' + n + '}').join(v[n]); } return s; }
function $(s, r){ return (r || document).querySelector(s); }
function $$(s, r){ return Array.prototype.slice.call((r || document).querySelectorAll(s)); }
function esc(s){ return String(s).replace(/[&<>"']/g, function(c){ return { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]; }); }
function fmtSize(b){
  if (b < 1024) return b + ' B';
  var u = ['KB', 'MB', 'GB', 'TB'], i = -1;
  do { b /= 1024; i++; } while (b >= 1024 && i < u.length - 1);
  return (b >= 10 ? b.toFixed(0) : b.toFixed(1)).replace('.', C.lang === 'de' ? ',' : '.') + ' ' + u[i];
}
function joinPath(d, n){ return d === '/' ? '/' + n : d + '/' + n; }
function baseName(p){ return p.split('/').pop(); }
function dirName(p){ var i = p.lastIndexOf('/'); return i <= 0 ? '/' : p.slice(0, i); }
function under(p, root){ return p === root || p.indexOf(root === '/' ? '/' : root + '/') === 0; }
function placeName(p){
  if (p === '/') return T.personal_files;
  var sp = (C.spaces || []).filter(function(s){ return under(p, s.path); })[0];
  if (sp) return p === sp.path ? sp.name : sp.name + ' / ' + p.slice(sp.path.length + 1).split('/').join(' / ');
  return p.slice(1).split('/').join(' / ');
}
function b64(s){ return btoa(unescape(encodeURIComponent(s))); }
function postJson(url, body){
  return fetch(url, { method: 'POST', credentials: 'same-origin', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })
    .then(function(r){ return r.json().catch(function(){ return {}; }).then(function(j){ return { ok: r.ok, status: r.status, body: j }; }); });
}

/* ---------- Zeilen und Auswahl ---------- */
var fb = $('#fb');
function area(){ return $('#file-area'); }
function wrap(){ return $('#file-area .f-wrap'); }
function rows(){ return $$('#file-area .f-row'); }
function visibleRows(){ return rows().filter(function(r){ return !r.hidden; }); }
function selected(){ return rows().filter(function(r){ return r.classList.contains('sel'); }); }
function paths(rs){ return rs.map(function(r){ return r.dataset.path; }); }
var anchor = null, focusRow = null;

function setSel(r, on){
  r.classList.toggle('sel', on);
  r.setAttribute('aria-selected', on ? 'true' : 'false');
  var c = r.querySelector('.row-chk'); if (c) c.checked = on;
}
function syncSel(){
  var s = selected(), v = visibleRows();
  if (fb) fb.classList.toggle('has-sel', s.length > 0);
  var cnt = $('#bulk-count'); if (cnt) cnt.textContent = tr('selected', { n: s.length });
  var all = $('#sel-all');
  if (all) { all.checked = v.length > 0 && s.length === v.length; all.indeterminate = s.length > 0 && s.length < v.length; }
}
function clearSel(){ rows().forEach(function(r){ setSel(r, false); }); syncSel(); }
function selectOnly(r){ rows().forEach(function(x){ setSel(x, x === r); }); anchor = r; syncSel(); }
function selectRange(to){
  var v = visibleRows(), a = v.indexOf(anchor || to), b2 = v.indexOf(to);
  if (a < 0) a = b2;
  var lo = Math.min(a, b2), hi = Math.max(a, b2);
  v.forEach(function(x, i){ setSel(x, i >= lo && i <= hi); });
  syncSel();
}
function setFocus(r, scroll){
  if (focusRow) focusRow.classList.remove('focused');
  focusRow = r || null;
  if (r) { r.classList.add('focused'); r.focus({ preventScroll: true }); if (scroll !== false) r.scrollIntoView({ block: 'nearest' }); }
}
function targetRows(r){ var s = selected(); return (r && s.indexOf(r) < 0) ? [r] : (s.length ? s : (r ? [r] : [])); }

/* ---------- Ansicht, Sortierung, Filter ---------- */
var sortState = (function(){ try { return JSON.parse(localStorage.getItem('mokka_sort')) || {}; } catch (e) { return {}; } })();
if (!sortState.key) sortState = { key: 'name', dir: 1 };
var filterVal = 'all';
var FILTERS = {
  folder: function(k){ return k === 'folder'; },
  image: function(k){ return k === 'image'; },
  doc: function(k){ return ['doc', 'sheet', 'slides', 'text', 'code'].indexOf(k) >= 0; },
  pdf: function(k){ return k === 'pdf'; },
  media: function(k){ return k === 'audio' || k === 'video'; },
  archive: function(k){ return k === 'archive'; },
  other: function(k){ return k === 'other'; }
};
function getSavedViewForDir(){
  var map = {};
  try { map = JSON.parse(localStorage.getItem('mokka_view_by_dir') || '{}'); } catch (_) {}
  var dir = (C && C.path) || '/';
  var v = map[dir] || localStorage.getItem('mokka_view_mode') || 'list';
  return (v === 'grid' || v === 'stream') ? v : 'list';
}
function saveViewForDir(mode){
  localStorage.setItem('mokka_view_mode', mode);
  var map = {};
  try { map = JSON.parse(localStorage.getItem('mokka_view_by_dir') || '{}'); } catch (_) {}
  var dir = (C && C.path) || '/';
  delete map[dir];
  map[dir] = mode;
  var keys = Object.keys(map);
  while (keys.length > 200) { delete map[keys.shift()]; }
  try { localStorage.setItem('mokka_view_by_dir', JSON.stringify(map)); } catch (_) {}
}
function applyView(){
  var mode = getSavedViewForDir();
  var w = wrap();
  if (w) {
    w.classList.toggle('grid', mode === 'grid');
    w.hidden = (mode === 'stream');
  }
  var psRoot = $('#photo-stream'), psCtrl = $('#ps-controls');
  if (psRoot) psRoot.hidden = (mode !== 'stream');
  if (psCtrl) psCtrl.hidden = (mode !== 'stream');
  $$('[data-view]').forEach(function(b){ b.classList.toggle('active', b.dataset.view === mode); });
  if (mode === 'stream') initPhotoStream();
}
function applySort(){
  var body = $('#file-area .f-body'); if (!body) return;
  var k = sortState.key, d = sortState.dir;
  var list = rows().slice().sort(function(a, b){
    var da = a.dataset.dir === '1', db = b.dataset.dir === '1';
    if (da !== db) return da ? -1 : 1;
    var r = 0;
    if (k === 'size') r = Number(a.dataset.bytes) - Number(b.dataset.bytes);
    else if (k === 'mtime') r = Number(a.dataset.mtime) - Number(b.dataset.mtime);
    else if (k === 'kind') r = (a.dataset.kind || '').localeCompare(b.dataset.kind || '');
    if (r === 0) r = (a.dataset.name || '').localeCompare(b.dataset.name || '', undefined, { numeric: true, sensitivity: 'base' });
    return r * d;
  });
  list.forEach(function(r){ body.appendChild(r); });
  var sel = $('#fb-sort'); if (sel) sel.value = k;
  var dirBtn = $('#fb-dir');
  if (dirBtn) { dirBtn.classList.toggle('desc', d < 0); var lbl = d < 0 ? T.desc : T.asc; dirBtn.title = lbl; dirBtn.setAttribute('aria-label', lbl); }
  $$('.th-sort').forEach(function(b){
    var on = b.dataset.sort === k; b.classList.toggle('active', on);
    b.querySelector('.sort-ind').textContent = on ? (d > 0 ? '\u2193' : '\u2191') : '';
  });
}
function setSort(k, d){ sortState = { key: k, dir: d }; localStorage.setItem('mokka_sort', JSON.stringify(sortState)); applySort(); }
function applyFilter(){
  var f = FILTERS[filterVal], any = false;
  rows().forEach(function(r){
    var show = !f || f(r.dataset.kind);
    r.hidden = !show;
    if (!show) setSel(r, false);
    any = any || show;
  });
  var stream = getSavedViewForDir() === 'stream';
  var nm = $('#file-area .fb-nomatch'); if (nm) nm.hidden = stream || any || rows().length === 0;
  var w = wrap(); if (w) w.hidden = stream || (!any && rows().length > 0);
  syncSel();
}
function initArea(){ applyView(); applySort(); applyFilter(); syncSel(); }

var refreshing = null;
function refreshList(){
  if (refreshing) return refreshing;
  var keep = paths(selected());
  refreshing = fetch(location.href, { credentials: 'same-origin' }).then(function(r){ return r.text(); }).then(function(html){
    var doc = new DOMParser().parseFromString(html, 'text/html');
    var fresh = doc.getElementById('file-area'), cur = area();
    if (fresh && cur) {
      cur.replaceWith(document.adoptNode(fresh));
      focusRow = null;
      rows().forEach(function(r){ if (keep.indexOf(r.dataset.path) >= 0) setSel(r, true); });
      initArea();
    }
    if (window.loadUsage) window.loadUsage();
  }).catch(function(){}).then(function(){ refreshing = null; });
  return refreshing;
}

/* ---------- Hinweis mit Rückgängig ---------- */
var toastTimer = null;
function toast(msg, opts){
  opts = opts || {};
  var el = $('#toast'); if (!el) return;
  $('#toast-text').textContent = msg;
  el.classList.toggle('err', !!opts.error);
  var u = $('#toast-undo');
  u.hidden = !opts.undo;
  u.onclick = opts.undo ? function(){ hideToast(); opts.undo(); } : null;
  el.hidden = false;
  clearTimeout(toastTimer);
  toastTimer = setTimeout(hideToast, opts.undo ? 9000 : 5000);
}
function hideToast(){ var el = $('#toast'); if (el) el.hidden = true; }

/* ---------- Aktionen ---------- */
function trashRows(rs){
  if (!rs.length) return;
  postJson('/api/fs/trash', { paths: paths(rs) }).then(function(res){
    var items = (res.body && res.body.items) || [], failed = (res.body && res.body.failed) || [];
    refreshList();
    if (items.length) {
      var ids = items.map(function(i){ return i.id; });
      var msg = items.length === 1 ? tr('deleted_1', { name: items[0].name }) : tr('deleted_n', { n: items.length });
      if (failed.length) msg += ' · ' + tr('failed_items', { names: failed.map(baseName).join(', ') });
      toast(msg, { undo: function(){
        postJson('/api/fs/restore', { ids: ids }).then(function(r){
          refreshList();
          toast(tr('restored_n', { n: (r.body && r.body.restored) || 0 }));
        });
      } });
    } else {
      toast(failed.length ? tr('failed_items', { names: failed.map(baseName).join(', ') }) : T.action_failed, { error: true });
    }
  }).catch(function(){ toast(T.action_failed, { error: true }); });
}
function toggleFav(rs){
  if (!rs.length) return;
  var allFav = rs.every(function(r){ return r.dataset.fav === '1'; });
  Promise.all(rs.map(function(r){
    var body = new URLSearchParams({ node_id: r.dataset.id, action: allFav ? 'remove' : 'add', back: C.fav ? '/favorites' : C.path });
    return fetch('/actions/favorite', { method: 'POST', credentials: 'same-origin', body: body, redirect: 'manual' });
  })).then(refreshList);
}
function zipDownload(rs){
  if (!rs.length) return;
  if (rs.length === 1 && rs[0].dataset.dir !== '1') { location.href = '/api/download?path=' + encodeURIComponent(rs[0].dataset.path) + '&dl=1'; return; }
  var f = document.createElement('form');
  f.method = 'post'; f.action = '/api/zip'; f.hidden = true;
  var ta = document.createElement('textarea'); ta.name = 'paths'; ta.value = paths(rs).join('\n');
  f.appendChild(ta); document.body.appendChild(f); f.submit(); f.remove();
}
function transfer(ps, dst, mode){
  return postJson('/api/fs/transfer', { paths: ps, dst_dir: dst, mode: mode }).then(function(res){
    var done = (res.body && res.body.done) || 0, failed = (res.body && res.body.failed) || [];
    refreshList();
    var msg = done ? tr(mode === 'copy' ? 'copied_n' : 'moved_n', { n: done }) : '';
    if (failed.length) msg += (msg ? ' · ' : '') + tr('failed_items', { names: failed.join(', ') });
    toast(msg || T.action_failed, { error: !done });
  }).catch(function(){ toast(T.action_failed, { error: true }); });
}
function openRow(r){
  if (!r) return;
  if (r.dataset.dir === '1' || r.dataset.office === '1') { location.href = r.querySelector('.f-link').href; return; }
  openPreview(r);
}
function act(name, r){
  closeCtxMenus();
  switch (name) {
    case 'preview': openPreview(r); break;
    case 'info': window.openDetails(r); break;
    case 'rename': window.openRenameModal(r); break;
    case 'move': case 'copy': openMoveDialog(targetRows(r), name); break;
    case 'fav': toggleFav(targetRows(r)); break;
    case 'zip': zipDownload(targetRows(r)); break;
    case 'trash': trashRows(targetRows(r)); break;
  }
}
function openMenuAt(r, x, y){
  var wrapEl = r.querySelector('.menu-wrap'), m = wrapEl && wrapEl.querySelector('.ctx-menu');
  if (!m) return;
  closeCtxMenus();
  m.classList.add('open', 'at-pointer');
  var w = m.offsetWidth, h = m.offsetHeight;
  m.style.left = Math.max(8, Math.min(x, innerWidth - w - 8)) + 'px';
  m.style.top = Math.max(8, Math.min(y, innerHeight - h - 8)) + 'px';
}
function resetMenu(m){ m.classList.remove('at-pointer'); m.style.left = ''; m.style.top = ''; }

/* ---------- Klicks ---------- */
document.addEventListener('click', function(e){
  var t = e.target;
  var up = t.closest('[data-upload]');
  if (up) { closeCtxMenus(); $(up.dataset.upload === 'folder' ? '#up-folder' : '#up-files').click(); return; }
  var v = t.closest('[data-view]');
  if (v) { saveViewForDir(v.dataset.view); applyView(); return; }
  var th = t.closest('.th-sort');
  if (th) { var k = th.dataset.sort; setSort(k, sortState.key === k ? -sortState.dir : 1); return; }
  if (t.closest('#fb-dir')) { setSort(sortState.key, -sortState.dir); return; }
  var bulk = t.closest('[data-bulk]');
  if (bulk) {
    var s = selected();
    switch (bulk.dataset.bulk) {
      case 'clear': clearSel(); break;
      case 'zip': zipDownload(s); break;
      case 'move': case 'copy': openMoveDialog(s, bulk.dataset.bulk); break;
      case 'fav': toggleFav(s); break;
      case 'trash': trashRows(s); break;
    }
    return;
  }
  if (t.closest('[data-toast="close"]')) { hideToast(); return; }
  var r = t.closest('#file-area .f-row');
  if (!r) return;
  var a = t.closest('[data-act]');
  if (a) {
    if (a.dataset.act === 'menu') {
      var m = a.parentElement.querySelector('.ctx-menu');
      if (m) resetMenu(m);
      e.stopPropagation();
      toggleCtxMenu(e, a);
      return;
    }
    e.preventDefault(); act(a.dataset.act, r); return;
  }
  if (t.closest('.ctx-menu')) return;
  var link = t.closest('.f-link');
  if (link) {
    if (e.ctrlKey || e.metaKey || e.shiftKey) { e.preventDefault(); }
    else if (r.dataset.dir === '1' || r.dataset.office === '1') { return; }
    else { e.preventDefault(); openPreview(r); return; }
  }
  if (t.closest('.row-chk')) return;
  if (t.closest('a, button, input, label, select')) return;
  if (e.shiftKey) selectRange(r);
  else if (e.ctrlKey || e.metaKey) { setSel(r, !r.classList.contains('sel')); anchor = r; syncSel(); }
  else if (matchMedia('(hover: none)').matches) { openRow(r); return; }
  else selectOnly(r);
  setFocus(r, false);
});
document.addEventListener('change', function(e){
  var t = e.target;
  if (t.matches('.row-chk')) {
    var r = t.closest('.f-row');
    if (e.shiftKey || t._shift) selectRange(r); else { setSel(r, t.checked); anchor = r; syncSel(); }
    return;
  }
  if (t.id === 'sel-all') { visibleRows().forEach(function(r){ setSel(r, t.checked); }); syncSel(); return; }
  if (t.id === 'fb-sort') { setSort(t.value, sortState.dir); return; }
  if (t.id === 'fb-filter') { filterVal = t.value; applyFilter(); return; }
  if (t.id === 'up-files' || t.id === 'up-folder') {
    var list = Array.prototype.slice.call(t.files || []).map(function(f){ return { file: f, rel: f.webkitRelativePath || f.name }; });
    t.value = '';
    if (list.length) startUploads(list, [], C.path);
  }
});
document.addEventListener('mousedown', function(e){ var c = e.target.closest('.row-chk'); if (c) c._shift = e.shiftKey; });
document.addEventListener('dblclick', function(e){
  var r = e.target.closest('#file-area .f-row');
  if (r && !e.target.closest('a, button, input, .menu-wrap')) openRow(r);
});
document.addEventListener('contextmenu', function(e){
  var r = e.target.closest('#file-area .f-row');
  if (!r || e.target.closest('input')) return;
  e.preventDefault();
  if (!r.classList.contains('sel')) selectOnly(r);
  setFocus(r, false);
  openMenuAt(r, e.clientX, e.clientY);
});

/* ---------- Tastatur ---------- */
function modalOpen(){ return !!$('.modal-backdrop.open'); }
function gridCols(){
  var w = wrap(); if (!w || !w.classList.contains('grid')) return 1;
  var b = $('#file-area .f-body'); return getComputedStyle(b).gridTemplateColumns.split(' ').length || 1;
}
document.addEventListener('keydown', function(e){
  var pv = $('#pv');
  if (pv && !pv.hidden) {
    if (e.key === 'Escape') { e.preventDefault(); closePreview(); }
    else if (e.key === 'ArrowLeft') { e.preventDefault(); stepPreview(-1); }
    else if (e.key === 'ArrowRight') { e.preventDefault(); stepPreview(1); }
    return;
  }
  if (e.key === 'Escape') {
    if (modalOpen()) { closeModals(); return; }
    if ($('.dropdown-menu.open')) { closeCtxMenus(); return; }
    clearSel(); return;
  }
  if (modalOpen() || e.target.closest('input, textarea, select, [contenteditable]')) return;
  if (!area()) return;
  var v = visibleRows(); if (!v.length) return;
  var mod = e.ctrlKey || e.metaKey;
  var cur = focusRow && v.indexOf(focusRow) >= 0 ? focusRow : null;
  var idx = cur ? v.indexOf(cur) : -1;
  var cols = gridCols();
  var step = { ArrowDown: cols, ArrowUp: -cols, ArrowRight: cols > 1 ? 1 : 0, ArrowLeft: cols > 1 ? -1 : 0 }[e.key];
  if (step !== undefined && step !== 0) {
    e.preventDefault();
    var n = idx < 0 ? 0 : Math.max(0, Math.min(v.length - 1, idx + step));
    setFocus(v[n]);
    if (e.shiftKey) { if (!anchor) anchor = cur || v[n]; selectRange(v[n]); }
    else if (!mod) selectOnly(v[n]);
    return;
  }
  if (e.key === 'Home' || e.key === 'End') { e.preventDefault(); var h = v[e.key === 'Home' ? 0 : v.length - 1]; setFocus(h); selectOnly(h); return; }
  if (mod && (e.key === 'a' || e.key === 'A')) { e.preventDefault(); v.forEach(function(r){ setSel(r, true); }); syncSel(); return; }
  if (e.key === ' ' && cur) { e.preventDefault(); setSel(cur, !cur.classList.contains('sel')); anchor = cur; syncSel(); return; }
  if (e.key === 'Enter' && (cur || selected().length === 1)) { e.preventDefault(); openRow(cur || selected()[0]); return; }
  if (e.key === 'Delete' || (e.key === 'Backspace' && e.metaKey)) {
    var s = selected(); if (!s.length && cur) s = [cur];
    if (s.length) { e.preventDefault(); trashRows(s); }
    return;
  }
  if (e.key === 'F2') { var one = selected().length === 1 ? selected()[0] : cur; if (one) { e.preventDefault(); window.openRenameModal(one); } }
});

/* ---------- Ziehen und Ablegen ---------- */
var dragPaths = null, dragDepth = 0;
function isFilesDrag(e){ var t = e.dataTransfer && e.dataTransfer.types; return !!t && Array.prototype.indexOf.call(t, 'Files') >= 0 && !dragPaths; }
function dropTargetOf(el){
  var r = el.closest && el.closest('#file-area .f-row.is-dir');
  if (r) return { el: r, path: r.dataset.path };
  var d = el.closest && el.closest('[data-drop]');
  if (d) return { el: d, path: d.dataset.drop };
  var tr2 = el.closest && el.closest('[data-drop-trash]');
  if (tr2 && dragPaths) return { el: tr2, trash: true };
  return null;
}
function clearDropMarks(){ $$('.drop-target').forEach(function(x){ x.classList.remove('drop-target'); }); }
function showOverlay(text){ var o = $('#drop-overlay'); if (!o) return; $('#drop-text').innerHTML = text; o.hidden = false; }
function hideOverlay(){ var o = $('#drop-overlay'); if (o) o.hidden = true; dragDepth = 0; clearDropMarks(); }
function bold(s){ return '<b>' + esc(s) + '</b>'; }

document.addEventListener('dragstart', function(e){
  var r = e.target.closest && e.target.closest('#file-area .f-row');
  if (!r) return;
  if (!r.classList.contains('sel')) selectOnly(r);
  var s = selected();
  dragPaths = paths(s);
  s.forEach(function(x){ x.classList.add('dragging'); });
  e.dataTransfer.effectAllowed = 'copyMove';
  e.dataTransfer.setData('text/plain', dragPaths.join('\n'));
});
document.addEventListener('dragend', function(){
  $$('.f-row.dragging').forEach(function(x){ x.classList.remove('dragging'); });
  dragPaths = null; hideOverlay();
});
document.addEventListener('dragenter', function(e){
  if (isFilesDrag(e)) {
    if (C.fav) return;
    dragDepth++;
    if (dragDepth === 1) showOverlay(tr('drop_here', { target: bold(placeName(C.path)) }));
  }
});
document.addEventListener('dragleave', function(e){
  if (isFilesDrag(e) && !C.fav) { dragDepth = Math.max(0, dragDepth - 1); if (dragDepth === 0) hideOverlay(); }
});
document.addEventListener('dragover', function(e){
  var files = isFilesDrag(e);
  if (!files && !dragPaths) return;
  var tgt = dropTargetOf(e.target);
  clearDropMarks();
  if (dragPaths) {
    if (!tgt) return;
    if (!tgt.trash && dragPaths.some(function(p){ return under(tgt.path, p) || dirName(p) === tgt.path; })) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = tgt.trash ? 'move' : ((e.altKey || e.ctrlKey) ? 'copy' : 'move');
    tgt.el.classList.add('drop-target');
    return;
  }
  if (C.fav && !tgt) return;
  e.preventDefault();
  e.dataTransfer.dropEffect = 'copy';
  if (tgt && !tgt.trash) { tgt.el.classList.add('drop-target'); showOverlay(tr('drop_here', { target: bold(placeName(tgt.path)) })); }
  else if (!C.fav) showOverlay(tr('drop_here', { target: bold(placeName(C.path)) }));
});
document.addEventListener('drop', function(e){
  var tgt = dropTargetOf(e.target);
  if (dragPaths) {
    e.preventDefault();
    var ps = dragPaths, copy = e.altKey || e.ctrlKey;
    hideOverlay();
    if (!tgt) return;
    if (tgt.trash) { trashRows(rows().filter(function(r){ return ps.indexOf(r.dataset.path) >= 0; })); return; }
    if (ps.some(function(p){ return under(tgt.path, p) || dirName(p) === tgt.path; })) return;
    transfer(ps, tgt.path, copy ? 'copy' : 'move');
    return;
  }
  if (!isFilesDrag(e)) return;
  e.preventDefault();
  hideOverlay();
  var dest = tgt && !tgt.trash ? tgt.path : (C.fav ? null : C.path);
  if (!dest) return;
  collectDropped(e.dataTransfer).then(function(res){ if (res.files.length || res.dirs.length) startUploads(res.files, res.dirs, dest); });
});

function collectDropped(dt){
  // Snapshot dt.files synchronously during the drop event (Safari/WebKit clears DataTransfer afterwards
  // and may return a webkitGetAsEntry() only for the first item when multiple files are dropped).
  var rawFiles = Array.prototype.slice.call(dt.files || []);
  var rawItems = Array.prototype.slice.call(dt.items || []);
  var entries = [], syncFiles = [], hasDir = false;
  rawItems.forEach(function(it){
    if (it.kind !== 'file') return;
    var en = it.webkitGetAsEntry ? it.webkitGetAsEntry() : null;
    if (en && en.isDirectory) {
      hasDir = true;
      entries.push(en);
    } else if (en) {
      entries.push(en);
    } else if (it.getAsFile) {
      var f = it.getAsFile();
      if (f) syncFiles.push(f);
    }
  });
  if (!hasDir) {
    var list = rawFiles.length >= syncFiles.length ? rawFiles : syncFiles;
    if (list.length) {
      return Promise.resolve({ files: list.map(function(f){ return { file: f, rel: f.name }; }), dirs: [] });
    }
  }
  var out = { files: [], dirs: [] };
  var seenTop = {};
  function walk(entry, prefix){
    if (entry.isFile) {
      return new Promise(function(res){
        entry.file(function(f){
          if (!prefix) seenTop[f.name] = true;
          out.files.push({ file: f, rel: prefix + f.name });
          res();
        }, function(){ res(); });
      });
    }
    if (!entry.isDirectory) return Promise.resolve();
    if (!prefix) seenTop[entry.name] = true;
    var rel = prefix + entry.name, reader = entry.createReader(), kids = [];
    out.dirs.push(rel);
    return new Promise(function(res){
      (function read(){
        reader.readEntries(function(batch){
          if (!batch.length) { Promise.all(kids.map(function(k){ return walk(k, rel + '/'); })).then(res); return; }
          kids = kids.concat(Array.prototype.slice.call(batch)); read();
        }, function(){ res(); });
      })();
    });
  }
  return Promise.all(entries.map(function(en){ return walk(en, ''); })).then(function(){
    syncFiles.concat(rawFiles).forEach(function(f){
      if (f && f.name && !seenTop[f.name] && (f.size > 0 || f.type)) {
        seenTop[f.name] = true;
        out.files.push({ file: f, rel: f.name });
      }
    });
    return out;
  });
}

/* ---------- Uploads (TUS über crema) ---------- */
var items = [], active = 0, renderQueued = false, refreshTimer = null;

function freeName(name, taken, isDir){
  var stem = name, ext = '';
  var dot = name.lastIndexOf('.');
  if (!isDir && dot > 0) { stem = name.slice(0, dot); ext = name.slice(dot); }
  for (var n = 1; n < 10000; n++) { var c = stem + ' (' + n + ')' + ext; if (!taken[c.toLowerCase()]) return c; }
  return stem + ' (' + Date.now() + ')' + ext;
}
function askConflict(name, target){
  return new Promise(function(res){
    var m = $('#conflict-modal');
    $('#conflict-text').textContent = tr('conflict_text', { name: name, target: placeName(target) });
    $('#conflict-all').checked = false;
    m.classList.add('open');
    m._answer = function(choice){ m.classList.remove('open'); m._answer = null; res({ choice: choice, all: $('#conflict-all').checked }); };
    setTimeout(function(){ var b = m.querySelector('[data-conflict="replace"]'); if (b) b.focus(); }, 30);
  });
}
document.addEventListener('click', function(e){
  var b = e.target.closest('[data-conflict]'), m = $('#conflict-modal');
  if (b && m && m._answer) m._answer(b.dataset.conflict);
});

function startUploads(files, dirs, target){
  // Name clashes are decided per top-level item (a file, or a dropped folder).
  var tops = {};
  files.forEach(function(f){ var top = f.rel.split('/')[0]; tops[top] = tops[top] || { dir: f.rel.indexOf('/') > 0 }; });
  dirs.forEach(function(d){ var top = d.split('/')[0]; tops[top] = { dir: true }; });
  fetch('/api/children?path=' + encodeURIComponent(target), { credentials: 'same-origin' })
    .then(function(r){ return r.ok ? r.json() : []; })
    .catch(function(){ return []; })
    .then(function(existing){
      var taken = {};
      existing.forEach(function(x){ taken[x.name.toLowerCase()] = true; });
      var names = Object.keys(tops), rename = {}, skip = {}, always = null, i = 0;
      function next(){
        if (i >= names.length) return Promise.resolve();
        var n = names[i++];
        if (!taken[n.toLowerCase()]) { taken[n.toLowerCase()] = true; return next(); }
        var decide = always ? Promise.resolve({ choice: always }) : askConflict(n, target);
        return decide.then(function(ans){
          if (ans.all) always = ans.choice;
          if (ans.choice === 'skip') skip[n] = true;
          else if (ans.choice === 'keep') { var nn = freeName(n, taken, tops[n].dir); rename[n] = nn; taken[nn.toLowerCase()] = true; }
          return next();
        });
      }
      return next().then(function(){
        function fix(rel){
          var parts = rel.split('/');
          if (skip[parts[0]]) return null;
          if (rename[parts[0]]) parts[0] = rename[parts[0]];
          return parts.join('/');
        }
        var todo = [];
        files.forEach(function(f){ var r = fix(f.rel); if (r) todo.push({ file: f.file, rel: r }); });
        var needDirs = {};
        dirs.forEach(function(d){ var r = fix(d); if (r) needDirs[joinPath(target, r)] = true; });
        todo.forEach(function(f){ if (f.rel.indexOf('/') > 0) needDirs[joinPath(target, dirName('/' + f.rel).slice(1))] = true; });
        var dirList = Object.keys(needDirs);
        var ready = dirList.length ? postJson('/api/fs/mkdirs', { paths: dirList }) : Promise.resolve({ ok: true });
        return ready.then(function(){
          todo.forEach(function(f){ enqueue(f.file, f.rel, target); });
          if (dirList.length && !todo.length) scheduleRefresh();
        });
      });
    });
}
function enqueue(file, rel, target){
  var it = { file: file, rel: rel, path: joinPath(target, rel), size: file.size, loaded: 0, offset: 0, status: 'waiting', url: null, xhr: null, error: '' };
  items.push(it);
  var panel = $('#up-panel'); panel.hidden = false; panel.classList.remove('collapsed');
  render(); pump();
}
function pump(){
  while (active < PARALLEL) {
    var it = items.filter(function(x){ return x.status === 'waiting'; })[0];
    if (!it) break;
    start(it);
  }
  render();
}
function fail(it, msg){
  if (it.status !== 'uploading') return;
  it.status = 'error'; it.error = msg || T.failed; it.xhr = null; active--; pump();
}
function start(it){
  it.status = 'uploading'; active++;
  var begin = it.url ? resume(it) : create(it);
  begin.then(function(ok){ if (ok && it.status === 'uploading') sendChunk(it); });
}
function create(it){
  var meta = 'path ' + b64(it.path) + ',filename ' + b64(baseName(it.path)) + ',filetype ' + b64(it.file.type || 'application/octet-stream');
  return fetch('/tus', { method: 'POST', credentials: 'same-origin', headers: { 'Tus-Resumable': TUS, 'Upload-Length': String(it.size), 'Upload-Metadata': meta } })
    .then(function(r){
      if (r.status === 201 && r.headers.get('Location')) {
        it.url = r.headers.get('Location'); it.offset = 0;
        if (it.status !== 'uploading') { fetch(it.url, { method: 'DELETE', credentials: 'same-origin', headers: { 'Tus-Resumable': TUS } }).catch(function(){}); it.url = null; return false; }
        return true;
      }
      fail(it, r.status === 403 ? T.no_permission : r.status === 413 ? T.too_large : T.failed);
      return false;
    }).catch(function(){ fail(it); return false; });
}
function resume(it){
  return fetch(it.url, { method: 'HEAD', credentials: 'same-origin', headers: { 'Tus-Resumable': TUS } }).then(function(r){
    if (r.ok) { it.offset = Number(r.headers.get('Upload-Offset') || 0); it.loaded = it.offset; return true; }
    it.url = null; return create(it);
  }).catch(function(){ fail(it); return false; });
}
function sendChunk(it){
  var end = Math.min(it.size, it.offset + CHUNK);
  var xhr = new XMLHttpRequest();
  it.xhr = xhr;
  xhr.open('PATCH', it.url);
  xhr.setRequestHeader('Tus-Resumable', TUS);
  xhr.setRequestHeader('Upload-Offset', String(it.offset));
  xhr.setRequestHeader('Content-Type', 'application/offset+octet-stream');
  xhr.upload.onprogress = function(ev){ it.loaded = it.offset + ev.loaded; queueRender(); };
  xhr.onload = function(){
    if (it.status !== 'uploading') return;
    if (xhr.status === 204) {
      it.offset = Number(xhr.getResponseHeader('Upload-Offset') || end);
      it.loaded = it.offset;
      if (it.offset >= it.size) { it.status = 'done'; it.xhr = null; active--; scheduleRefresh(); pump(); }
      else sendChunk(it);
    } else if (xhr.status === 409) {
      resume(it).then(function(ok){ if (ok && it.status === 'uploading') sendChunk(it); });
    } else fail(it, xhr.status === 403 ? T.no_permission : xhr.status === 413 ? T.too_large : T.failed);
  };
  xhr.onerror = function(){ fail(it); };
  xhr.send(it.size === 0 ? null : it.file.slice(it.offset, end));
}
function cancel(it){
  if (it.status === 'done' || it.status === 'cancelled') return;
  var wasActive = it.status === 'uploading';
  it.status = 'cancelled';
  if (it.xhr) { try { it.xhr.abort(); } catch (e) {} it.xhr = null; }
  if (it.url) { fetch(it.url, { method: 'DELETE', credentials: 'same-origin', headers: { 'Tus-Resumable': TUS } }).catch(function(){}); it.url = null; }
  it.loaded = 0; it.offset = 0;
  if (wasActive) active--;
  pump();
}
function retry(it){ if (it.status === 'error' || it.status === 'cancelled') { it.status = 'waiting'; it.error = ''; pump(); } }
function scheduleRefresh(){ clearTimeout(refreshTimer); refreshTimer = setTimeout(refreshList, 500); }
function queueRender(){ if (!renderQueued) { renderQueued = true; requestAnimationFrame(function(){ renderQueued = false; render(); }); } }
function render(){
  var list = $('#up-list'); if (!list) return;
  var live = items.filter(function(x){ return x.status !== 'cancelled'; });
  var done = items.filter(function(x){ return x.status === 'done'; }).length;
  var errs = items.filter(function(x){ return x.status === 'error'; }).length;
  var pending = items.filter(function(x){ return x.status === 'waiting' || x.status === 'uploading'; }).length;
  var total = 0, loaded = 0;
  live.forEach(function(x){ total += x.size; loaded += x.status === 'done' ? x.size : x.loaded; });
  var pct = total ? Math.round(loaded / total * 100) : (pending ? 0 : 100);
  var title = pending ? tr('uploading', { done: Math.min(done + 1, live.length), total: live.length }) + ' · ' + pct + ' %'
    : tr('upload_done', { n: done }) + (errs ? ' · ' + tr('upload_failed_n', { n: errs }) : '');
  $('#up-title').textContent = title;
  var bar = $('#up-bar'); bar.style.width = pct + '%'; bar.parentElement.classList.toggle('err', !pending && errs > 0);
  $('[data-up="cancel-all"]').hidden = !pending;
  list.innerHTML = items.map(function(x, i){
    var st, btn = '';
    var p = x.size ? Math.round(x.loaded / x.size * 100) : 0;
    if (x.status === 'uploading') { st = '<span class="progress"><span style="width:' + p + '%"></span></span><span>' + p + ' %</span>'; btn = 'cancel'; }
    else if (x.status === 'waiting') { st = esc(T.waiting); btn = 'cancel'; }
    else if (x.status === 'done') st = esc(T.done) + ' · ' + fmtSize(x.size);
    else if (x.status === 'cancelled') { st = esc(T.cancelled); btn = 'retry'; }
    else { st = esc(x.error || T.failed); btn = 'retry'; }
    var b2 = btn === 'cancel'
      ? '<button type="button" class="icon-btn" data-up-cancel="' + i + '" title="' + esc(T.cancel) + '" aria-label="' + esc(T.cancel) + '">\u00d7</button>'
      : btn === 'retry' ? '<button type="button" class="icon-btn" data-up-retry="' + i + '" title="' + esc(T.retry) + '" aria-label="' + esc(T.retry) + '">\u21bb</button>' : '<span></span>';
    var cls = x.status === 'error' ? ' is-error' : x.status === 'done' ? ' is-done' : '';
    return '<div class="up-item' + cls + '"><span class="f-icon">' + (UP_ICONS[kindOf(x.rel)] || UP_ICONS.other) + '</span>'
      + '<span class="up-name" title="' + esc(x.path) + '">' + esc(x.rel) + '</span>' + b2
      + '<span class="up-status">' + st + '</span></div>';
  }).join('');
}
var UP_ICONS = {};
function kindOf(name){
  var ext = (name.split('/').pop().split('.').length > 1) ? name.split('.').pop().toLowerCase() : '';
  var map = { image: 'jpg jpeg png gif webp svg bmp avif heic tif tiff', pdf: 'pdf', doc: 'doc docx odt rtf', sheet: 'xls xlsx ods csv',
    slides: 'ppt pptx odp', archive: 'zip tar gz tgz 7z rar', audio: 'mp3 wav ogg flac m4a', video: 'mp4 mov mkv webm', text: 'txt md log', code: 'js ts rs py json html css yml yaml toml xml sh' };
  for (var k in map) if ((' ' + map[k] + ' ').indexOf(' ' + ext + ' ') >= 0) return k;
  return 'other';
}
['image', 'pdf', 'doc', 'sheet', 'slides', 'archive', 'audio', 'video', 'text', 'code', 'other'].forEach(function(k){
  UP_ICONS[k] = '<svg class="ft ft-' + k + '" viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><path class="ft-body" d="M6.6 2.6h7.3l4.9 4.9v13a1 1 0 0 1-1 1H6.6a1 1 0 0 1-1-1v-16.9a1 1 0 0 1 1-1z"/><path class="ft-fold" d="M13.6 2.8v3.9a1 1 0 0 0 1 1h4"/><rect class="ft-band" x="7.5" y="14.5" width="9" height="3.2" rx="1"/></svg>';
});
document.addEventListener('click', function(e){
  var c = e.target.closest('[data-up-cancel]'); if (c) { cancel(items[Number(c.dataset.upCancel)]); return; }
  var r = e.target.closest('[data-up-retry]'); if (r) { retry(items[Number(r.dataset.upRetry)]); return; }
  var u = e.target.closest('[data-up]'); if (!u) return;
  var panel = $('#up-panel');
  if (u.dataset.up === 'collapse') panel.classList.toggle('collapsed');
  else if (u.dataset.up === 'cancel-all') items.forEach(cancel);
  else if (u.dataset.up === 'close') {
    if (items.some(function(x){ return x.status === 'waiting' || x.status === 'uploading'; })) { panel.classList.add('collapsed'); return; }
    items = []; panel.hidden = true;
  }
});
window.addEventListener('beforeunload', function(e){
  if (items.some(function(x){ return x.status === 'waiting' || x.status === 'uploading'; })) { e.preventDefault(); e.returnValue = ''; }
});

/* ---------- Zielordner-Dialog ---------- */
var moveState = null;
var FOLDER_SVG = '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>';
var CHEV_SVG = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="9 6 15 12 9 18"/></svg>';
function openMoveDialog(rs, mode){
  if (!rs.length) return;
  closeCtxMenus();
  moveState = { paths: paths(rs), mode: mode, target: null };
  $('#move-title').textContent = mode === 'copy' ? T.copy_to : T.move_to;
  var go = $('#move-go'); go.textContent = mode === 'copy' ? T.copy_here : T.move_here; go.disabled = true;
  var tree = $('#move-tree'); tree.innerHTML = '';
  [{ name: T.personal_files, path: '/' }].concat(C.spaces || []).forEach(function(n){ tree.appendChild(treeNode(n, 0)); });
  $('#move-modal').classList.add('open');
  var first = tree.querySelector('.tree-row'); if (first) { toggleNode(first.parentElement); first.focus(); }
}
function treeNode(n, depth){
  var li = document.createElement('div');
  li.className = 'tree-item';
  li.dataset.path = n.path;
  var blocked = moveState.paths.some(function(p){ return under(n.path, p); });
  li.innerHTML = '<div class="tree-row' + (blocked ? ' disabled' : '') + '" role="treeitem" tabindex="0" aria-expanded="false" style="--d:' + depth + '">'
    + '<button type="button" class="tree-tog" tabindex="-1" aria-label="+">' + CHEV_SVG + '</button>' + FOLDER_SVG
    + '<span class="tree-name">' + esc(n.name) + '</span></div><div class="tree-kids" role="group" hidden></div>';
  li._depth = depth;
  return li;
}
function toggleNode(li){
  var row = li.querySelector('.tree-row'), kids = li.querySelector('.tree-kids');
  var open = row.getAttribute('aria-expanded') === 'true';
  if (open) { row.setAttribute('aria-expanded', 'false'); kids.hidden = true; return; }
  row.setAttribute('aria-expanded', 'true'); kids.hidden = false;
  if (li._loaded) return;
  li._loaded = true;
  fetch('/api/children?path=' + encodeURIComponent(li.dataset.path), { credentials: 'same-origin' })
    .then(function(r){ return r.ok ? r.json() : []; }).catch(function(){ return []; })
    .then(function(list){
      var dirs = list.filter(function(x){ return x.is_dir; });
      if (!dirs.length) { row.querySelector('.tree-tog').classList.add('leaf'); return; }
      dirs.forEach(function(d){ kids.appendChild(treeNode({ name: d.name, path: d.path }, li._depth + 1)); });
    });
}
function pickNode(li){
  var row = li.querySelector('.tree-row');
  if (row.classList.contains('disabled')) return;
  $$('#move-tree .tree-row.sel').forEach(function(x){ x.classList.remove('sel'); });
  row.classList.add('sel');
  moveState.target = li.dataset.path;
  $('#move-go').disabled = moveState.paths.every(function(p){ return dirName(p) === moveState.target; });
}
document.addEventListener('click', function(e){
  var tog = e.target.closest('#move-tree .tree-tog');
  if (tog) { toggleNode(tog.closest('.tree-item')); return; }
  var row = e.target.closest('#move-tree .tree-row');
  if (row) { pickNode(row.parentElement); return; }
  if (e.target.closest('#move-go') && moveState && moveState.target) {
    var st = moveState; closeModals(); transfer(st.paths, st.target, st.mode);
  }
});
document.addEventListener('dblclick', function(e){ var row = e.target.closest('#move-tree .tree-row'); if (row) toggleNode(row.parentElement); });
document.addEventListener('keydown', function(e){
  var row = e.target.closest && e.target.closest('#move-tree .tree-row');
  if (!row) return;
  var all = $$('#move-tree .tree-row').filter(function(x){ return x.offsetParent !== null; }), i = all.indexOf(row);
  if (e.key === 'ArrowDown' && all[i + 1]) { e.preventDefault(); all[i + 1].focus(); }
  else if (e.key === 'ArrowUp' && all[i - 1]) { e.preventDefault(); all[i - 1].focus(); }
  else if (e.key === 'ArrowRight' && row.getAttribute('aria-expanded') !== 'true') { e.preventDefault(); toggleNode(row.parentElement); }
  else if (e.key === 'ArrowLeft' && row.getAttribute('aria-expanded') === 'true') { e.preventDefault(); toggleNode(row.parentElement); }
  else if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); pickNode(row.parentElement); }
});

/* ---------- Vorschau ---------- */
var pvList = [], pvIdx = -1, pvToken = 0;
var IMG_OK = ['jpg', 'jpeg', 'png', 'gif', 'webp', 'svg', 'bmp', 'avif', 'ico'];
var VIDEO_OK = ['mp4', 'webm', 'ogv', 'm4v', 'mov'];
var AUDIO_OK = ['mp3', 'wav', 'ogg', 'oga', 'm4a', 'flac', 'aac', 'opus'];
function extOf(n){ var i = n.lastIndexOf('.'); return i > 0 ? n.slice(i + 1).toLowerCase() : ''; }
function dl(path, attach){ return '/api/download?path=' + encodeURIComponent(path) + (attach ? '&dl=1' : ''); }
function openPreview(r){
  pvList = visibleRows().filter(function(x){ return x.dataset.dir !== '1'; });
  pvIdx = pvList.indexOf(r);
  if (pvIdx < 0) return;
  var pv = $('#pv'); pv.hidden = false; pv.classList.remove('side-open');
  document.body.classList.add('pv-open');
  showPreview();
  pv.querySelector('[data-pv="close"]').focus();
}
function closePreview(){
  var pv = $('#pv'); pv.hidden = true; $('#pv-stage').innerHTML = '';
  document.body.classList.remove('pv-open');
  var r = pvList[pvIdx]; if (r && r.isConnected) { selectOnly(r); setFocus(r); }
}
function stepPreview(d){ var n = pvIdx + d; if (n >= 0 && n < pvList.length) { pvIdx = n; showPreview(); } }
function showPreview(){
  var r = pvList[pvIdx], d = r.dataset, token = ++pvToken;
  var stage = $('#pv-stage'), ext = extOf(d.name), kind = d.kind;
  $('#pv-name').textContent = d.name;
  $('#pv-count').textContent = (pvIdx + 1) + ' / ' + pvList.length;
  $('#pv-ic').innerHTML = (r.querySelector('.f-icon .ico-fallback') || r.querySelector('.f-icon')).innerHTML;
  $('#pv-size').textContent = d.size || '–';
  $('#pv-mod').textContent = d.modified || '–';
  $('#pv-type').textContent = d.ctype || ext.toUpperCase() || '–';
  $('#pv-loc').textContent = C.fav ? placeName(dirName(d.path)) : placeName(C.path);
  loadImageMeta(r, $('#pv-exif'), function(){ return token === pvToken; });
  $('#pv-dl').href = dl(d.path, true);
  $('#pv-share').href = d.share;
  var edit = $('#pv-edit');
  if (d.office === '1') { edit.hidden = false; edit.href = '/edit/' + encodeURIComponent(d.id) + '?path=' + encodeURIComponent(d.path); $('#pv-edit-label').textContent = T.edit_collabora; }
  else if (d.text === '1') { edit.hidden = false; edit.href = '/text-edit/' + encodeURIComponent(d.id) + '?path=' + encodeURIComponent(d.path); $('#pv-edit-label').textContent = T.edit_text; }
  else edit.hidden = true;
  var sim = $('#pv-similar');
  if (sim) {
    if (C.visual && kind === 'image' && d.id) { sim.hidden = false; sim.href = '/search?similar=' + encodeURIComponent(d.id); }
    else sim.hidden = true;
  }
  $('[data-pv="prev"]').disabled = pvIdx <= 0;
  $('[data-pv="next"]').disabled = pvIdx >= pvList.length - 1;
  var src = dl(d.path, false);
  if (kind === 'image' && IMG_OK.indexOf(ext) >= 0) stage.innerHTML = '<img src="' + esc(src) + '" alt="' + esc(d.name) + '"/>';
  else if (kind === 'pdf') stage.innerHTML = '<iframe src="' + esc(src) + '" title="' + esc(d.name) + '"></iframe>';
  else if (kind === 'video' && VIDEO_OK.indexOf(ext) >= 0) stage.innerHTML = '<video src="' + esc(src) + '" controls playsinline></video>';
  else if (kind === 'audio' && AUDIO_OK.indexOf(ext) >= 0) stage.innerHTML = '<audio src="' + esc(src) + '" controls></audio>';
  else if (kind === 'text' || kind === 'code' || ext === 'csv' || ext === 'tsv') {
    if (Number(d.bytes) > 2 * 1024 * 1024) { stage.innerHTML = noPreview(r, T.too_big_preview); return; }
    stage.innerHTML = '<div class="pv-doc"></div>';
    fetch(src, { credentials: 'same-origin' }).then(function(res){ return res.ok ? res.text() : Promise.reject(); }).then(function(txt){
      if (token !== pvToken) return;
      var box = stage.querySelector('.pv-doc');
      if (ext === 'md' || ext === 'markdown') { box.classList.add('md'); box.innerHTML = renderMd(txt); }
      else box.innerHTML = '<pre class="pv-text">' + esc(txt) + '</pre>';
    }).catch(function(){ if (token === pvToken) stage.innerHTML = noPreview(r, T.action_failed); });
  }
  else stage.innerHTML = noPreview(r, T.no_preview);
}
function noPreview(r, msg){
  var icon = r.querySelector('.f-thumb .ico-fallback') || r.querySelector('.f-thumb');
  return '<div class="pv-empty">' + (icon ? icon.innerHTML : '') + '<p>' + esc(msg) + '</p><a class="btn-primary" href="' + esc(dl(r.dataset.path, true)) + '" download>' + esc(T.download) + '</a></div>';
}
document.addEventListener('click', function(e){
  var b = e.target.closest('[data-pv]');
  if (b) {
    if (b.dataset.pv === 'close') closePreview();
    else if (b.dataset.pv === 'prev') stepPreview(-1);
    else if (b.dataset.pv === 'next') stepPreview(1);
    else if (b.dataset.pv === 'side') $('#pv').classList.toggle('side-open');
    return;
  }
  if (e.target.id === 'pv-stage') closePreview();
});

/* Kleiner Markdown-Renderer für die Vorschau: Text wird immer zuerst escaped. */
function renderMd(src){
  function inline(s){
    s = esc(s);
    s = s.replace(/`([^`]+)`/g, '<code>$1</code>');
    s = s.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>').replace(/__([^_]+)__/g, '<strong>$1</strong>');
    s = s.replace(/(^|[^*])\*([^*\s][^*]*)\*/g, '$1<em>$2</em>');
    s = s.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, function(m, t, u){
      return /^(https?:|mailto:|\/|#)/i.test(u.replace(/&amp;/g, '&')) ? '<a href="' + u + '" target="_blank" rel="noopener noreferrer">' + t + '</a>' : t;
    });
    return s;
  }
  var lines = src.replace(/\r\n?/g, '\n').split('\n'), out = [], i = 0, para = [];
  function flush(){ if (para.length) { out.push('<p>' + inline(para.join(' ')) + '</p>'); para = []; } }
  while (i < lines.length) {
    var l = lines[i], m;
    if (/^```/.test(l)) {
      flush(); var code = []; i++;
      while (i < lines.length && !/^```/.test(lines[i])) code.push(lines[i++]);
      out.push('<pre><code>' + esc(code.join('\n')) + '</code></pre>'); i++; continue;
    }
    if ((m = /^(#{1,6})\s+(.*)$/.exec(l))) { flush(); out.push('<h' + m[1].length + '>' + inline(m[2]) + '</h' + m[1].length + '>'); i++; continue; }
    if (/^\s*([-*_])\s*\1\s*\1[\s\-*_]*$/.test(l)) { flush(); out.push('<hr/>'); i++; continue; }
    if (/^>\s?/.test(l)) { flush(); var q = []; while (i < lines.length && /^>\s?/.test(lines[i])) q.push(lines[i++].replace(/^>\s?/, '')); out.push('<blockquote>' + inline(q.join(' ')) + '</blockquote>'); continue; }
    if ((m = /^\s*([-*+]|\d+[.)])\s+/.exec(l))) {
      flush(); var ordered = /\d/.test(m[1]), li = [];
      while (i < lines.length && /^\s*([-*+]|\d+[.)])\s+/.test(lines[i])) li.push('<li>' + inline(lines[i++].replace(/^\s*([-*+]|\d+[.)])\s+/, '')) + '</li>');
      out.push((ordered ? '<ol>' : '<ul>') + li.join('') + (ordered ? '</ol>' : '</ul>')); continue;
    }
    if (!l.trim()) { flush(); i++; continue; }
    para.push(l.trim()); i++;
  }
  flush();
  return out.join('\n');
}

/* ---------- Bestehende Dialoge (Neu, Umbenennen, Details) ---------- */
window.openCreateModal = function(kind, officeExt, officeTitle){
  closeCtxMenus();
  var t = C.createTitles || {};
  var form = $('#create-form'), title = $('#create-title'), inp = $('#create-name-input'), ext = $('#create-ext-input');
  ext.value = '';
  if (kind === 'mktxt') { form.action = '/actions/mkfile'; title.textContent = t.mktxt; inp.placeholder = 'notes.txt'; ext.value = 'txt'; }
  else if (kind === 'mkmd') { form.action = '/actions/mkfile'; title.textContent = t.mkmd; inp.placeholder = 'notes.md'; ext.value = 'md'; }
  else if (kind === 'office') { form.action = '/actions/mkfile'; title.textContent = officeTitle; inp.placeholder = t.phOffice + '.' + officeExt; ext.value = officeExt; }
  else if (kind === 'mkfile') { form.action = '/actions/mkfile'; title.textContent = t.mkfile; inp.placeholder = t.phFile; }
  else { form.action = '/actions/mkdir'; title.textContent = t.mkdir; inp.placeholder = t.phDir; }
  inp.value = '';
  $('#create-modal').classList.add('open');
  inp.focus();
};
window.toggleSubmenu = function(e, btn){
  e.stopPropagation();
  var w = btn.parentElement, open = w.classList.toggle('open');
  btn.setAttribute('aria-expanded', open ? 'true' : 'false');
  if (open) window.positionSubmenu(w);
};
window.positionSubmenu = function(w){
  var sub = w.querySelector('.submenu');
  if (!sub || matchMedia('(max-width: 720px)').matches) return;
  sub.style.top = '';
  requestAnimationFrame(function(){
    var r = sub.getBoundingClientRect(), over = r.bottom - (innerHeight - 8);
    if (over > 0) sub.style.top = 'calc(-.35rem - ' + Math.min(over, r.top - 8) + 'px)';
  });
};
window.openSpaceModalFromMenu = function(){ closeCtxMenus(); openSpaceModal(); };
window.closeModals = function(){ $$('.modal-backdrop.open').forEach(function(m){ if (m.id !== 'conflict-modal') m.classList.remove('open'); }); };
window.openRenameModal = function(r){
  closeCtxMenus();
  if (!r) return;
  $('#ren-src').value = r.dataset.path || '';
  var inp = $('#ren-name');
  inp.value = r.dataset.name || '';
  $('#rename-modal').classList.add('open');
  inp.focus();
  var dot = r.dataset.dir === '1' ? -1 : inp.value.lastIndexOf('.');
  inp.setSelectionRange(0, dot > 0 ? dot : inp.value.length);
};
/* ---------- Bild-Metadaten (EXIF, GPS) ---------- */
var metaCache = {};
function fmtNum(v, digits){ return Number(v).toLocaleString(C.lang, { maximumFractionDigits: digits }); }
function imageMetaHtml(m){
  var rows = [];
  function row(k, v){ if (v) rows.push('<dt>' + esc(k) + '</dt><dd>' + esc(v) + '</dd>'); }
  if (m.width && m.height) {
    var mp = m.width * m.height / 1e6;
    row(T.img_dimensions, m.width + ' × ' + m.height + ' px' + (mp >= 0.1 ? ' · ' + fmtNum(mp, 1) + ' MP' : ''));
  }
  if (m.taken_at) {
    var t = new Date(m.taken_at); // no zone: the camera's local time
    row(T.img_taken, isNaN(t) ? m.taken_at : t.toLocaleString(C.lang, { dateStyle: 'medium', timeStyle: 'short' }));
  }
  var cam = [m.camera_make, m.camera_model].filter(Boolean);
  // Many models repeat the make ("Apple" / "Apple iPhone 15").
  if (cam.length === 2 && cam[1].toLowerCase().indexOf(cam[0].toLowerCase().split(' ')[0]) === 0) cam.shift();
  row(T.img_camera, cam.join(' '));
  row(T.img_lens, m.lens);
  var exp = [];
  if (m.exposure_time) exp.push(m.exposure_time + (m.exposure_time.indexOf('/') > 0 ? ' s' : ''));
  if (m.f_number) exp.push('f/' + fmtNum(m.f_number, 1));
  if (m.iso) exp.push('ISO ' + m.iso);
  row(T.img_exposure, exp.join(' · '));
  if (m.focal_length) row(T.img_focal, fmtNum(m.focal_length, 1) + ' mm' + (m.focal_length_35mm && Math.round(m.focal_length) !== m.focal_length_35mm ? ' (' + m.focal_length_35mm + ' mm ' + T.img_focal_35 + ')' : ''));
  if (m.flash != null) row(T.img_flash, m.flash ? T.img_flash_on : T.img_flash_off);
  row(T.img_software, m.software);
  var html = rows.length ? '<dl class="kv">' + rows.join('') + '</dl>' : '';
  var g = m.gps;
  if (g) {
    var lat = Number(g.latitude), lon = Number(g.longitude), dd = 0.006;
    var pos = fmtNum(lat, 5) + ', ' + fmtNum(lon, 5) + (g.altitude != null ? ' · ' + fmtNum(g.altitude, 0) + ' m' : '');
    var embed = 'https://www.openstreetmap.org/export/embed.html?bbox=' + [lon - dd, lat - dd / 1.6, lon + dd, lat + dd / 1.6].map(function(x){ return x.toFixed(6); }).join('%2C') +
      '&layer=mapnik&marker=' + lat.toFixed(6) + '%2C' + lon.toFixed(6);
    var link = 'https://www.openstreetmap.org/?mlat=' + lat.toFixed(6) + '&mlon=' + lon.toFixed(6) + '#map=16/' + lat.toFixed(6) + '/' + lon.toFixed(6);
    html += '<div class="img-map">' +
      '<div class="img-map-head"><span>' + esc(T.img_position) + '</span><span class="img-map-pos">' + esc(pos) + '</span></div>' +
      '<iframe src="' + esc(embed) + '" title="' + esc(T.img_map) + '" loading="lazy" referrerpolicy="no-referrer" sandbox="allow-scripts allow-same-origin"></iframe>' +
      '<a href="' + esc(link) + '" target="_blank" rel="noopener noreferrer">' + esc(T.img_open_map) + ' ↗</a></div>';
  }
  return html ? '<div class="img-meta-title">' + esc(T.photo_info) + '</div>' + html : '';
}
// Fills `box` with the image's metadata; `still()` says whether the box
// still shows the same file once the answer arrives.
function loadImageMeta(r, box, still){
  box.hidden = true; box.innerHTML = '';
  if (!r || r.dataset.kind !== 'image') return;
  var d = r.dataset, key = d.path + '|' + d.etag;
  function show(m){ if (!still()) return; var h = m ? imageMetaHtml(m) : ''; box.innerHTML = h; box.hidden = !h; }
  if (key in metaCache) { show(metaCache[key]); return; }
  fetch('/api/image-meta?path=' + encodeURIComponent(d.path), { credentials: 'same-origin' })
    .then(function(res){ return res.ok ? res.json() : null; })
    .then(function(m){ metaCache[key] = m; show(m); })
    .catch(function(){ show(null); });
}
var detailsRow = null;

window.openDetails = function(r){
  if (!r) return;
  var d = r.dataset;
  $('#d-name').textContent = d.name || '';
  $('#d-modified').textContent = d.modified || '-';
  $('#d-size').textContent = d.size || '-';
  $('#d-ctype').textContent = d.ctype || '-';
  $('#d-etag').textContent = d.etag || '-';
  $('#d-id').textContent = d.id || '-';
  detailsRow = r;
  loadImageMeta(r, $('#d-exif'), function(){ return detailsRow === r; });
  var prev = $('#d-preview');
  if (d.thumb === '1') {
    prev.innerHTML = '<img src="/api/thumbnails/' + encodeURIComponent(d.id) + '?path=' + encodeURIComponent(d.path) + '&etag=' + encodeURIComponent(d.etag) + '" alt=""/>';
  } else {
    var ic = r.querySelector('.f-thumb'); prev.innerHTML = ic ? ic.innerHTML : '';
  }
  toggleDetails(true);
};

/* ---------- Photo Stream (Spec 006) ---------- */
var psState = {
  inited: false,
  items: [],
  subfolders: [],
  otherFiles: 0,
  nextCursor: null,
  loading: false,
  timeline: [],
  density: localStorage.getItem('mokka_ps_density') || 'medium',
  recursive: false
};
var PS_HEIGHTS = { compact: 140, medium: 200, large: 280 };
var PS_THUMBS = { compact: 400, medium: 600, large: 800 };

function psFormatDay(dayKey){
  if (!dayKey) return '';
  var now = new Date(), yest = new Date(Date.now() - 86400000);
  function ymd(dt){ return dt.getFullYear() + '-' + String(dt.getMonth()+1).padStart(2,'0') + '-' + String(dt.getDate()).padStart(2,'0'); }
  if (dayKey === ymd(now)) return C.lang === 'de' ? 'Heute' : 'Today';
  if (dayKey === ymd(yest)) return C.lang === 'de' ? 'Gestern' : 'Yesterday';
  var parts = dayKey.split('-');
  if (parts.length === 3) {
    var d = new Date(Number(parts[0]), Number(parts[1]) - 1, Number(parts[2]));
    return d.toLocaleDateString(C.lang || 'de', { day: 'numeric', month: 'long', year: 'numeric' });
  }
  return dayKey;
}

function psBrowseHref(path){
  return '/browse/' + path.replace(/^\/+/, '').split('/').map(encodeURIComponent).join('/');
}

function psFetchPage(opts){
  if (psState.loading) return;
  psState.loading = true;
  var reset = !!(opts && opts.reset);
  var url = '/api/photos?path=' + encodeURIComponent((C && C.path) || '/') +
    '&recursive=' + (psState.recursive ? '1' : '0') + '&limit=200';
  if (opts && opts.cursor) url += '&cursor=' + encodeURIComponent(opts.cursor);
  if (opts && opts.jumpMonth) url += '&jump_month=' + encodeURIComponent(opts.jumpMonth);
  fetch(url, { credentials: 'same-origin' })
    .then(function(r){ return r.ok ? r.json() : null; })
    .then(function(page){
      psState.loading = false;
      if (!page) return;
      if (reset) {
        psState.items = page.items || [];
        psState.subfolders = page.subfolders || [];
        psState.otherFiles = page.other_files_count || 0;
      } else {
        psState.items = psState.items.concat(page.items || []);
      }
      psState.nextCursor = page.next_cursor || null;
      renderPhotoStream();
    })
    .catch(function(){ psState.loading = false; });
}

function psFetchTimeline(){
  var url = '/api/photos/timeline?path=' + encodeURIComponent((C && C.path) || '/') +
    '&recursive=' + (psState.recursive ? '1' : '0');
  fetch(url, { credentials: 'same-origin' })
    .then(function(r){ return r.ok ? r.json() : []; })
    .then(function(buckets){
      psState.timeline = buckets || [];
      renderPsScrubber();
    })
    .catch(function(){});
}

function renderPsScrubber(){
  var root = $('#photo-stream'); if (!root) return;
  var old = root.querySelector('.ps-scrubber');
  if (old) old.remove();
  if (!psState.timeline || psState.timeline.length <= 1) return;
  var rail = document.createElement('div');
  rail.className = 'ps-scrubber';
  var nav = document.createElement('div');
  nav.className = 'ps-scrub-inner';
  rail.appendChild(nav);
  var seenYear = {};
  psState.timeline.forEach(function(b){
    var ym = b.year + '-' + String(b.month).padStart(2, '0');
    var lbl = seenYear[b.year] ? String(b.month).padStart(2, '0') : String(b.year);
    seenYear[b.year] = true;
    var btn = document.createElement('button');
    btn.type = 'button';
    btn.className = 'ps-scrub-btn';
    btn.textContent = lbl;
    btn.title = ym + ' (' + b.count + ')';
    btn.onclick = function(){ psFetchPage({ reset: true, jumpMonth: ym }); };
    nav.appendChild(btn);
  });
  root.appendChild(rail);
}

function psOpenItem(item){
  var existing = document.querySelector('#file-area .f-row[data-id="' + item.id + '"]');
  if (existing && typeof openPreview === 'function') {
    openPreview(existing);
    return;
  }
  window.location.href = '/preview/' + encodeURIComponent(item.id) + '?path=' + encodeURIComponent(item.path);
}

var PS_FOLDER_SVG = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/></svg>';
function renderPhotoStream(){
  var root = $('#photo-stream'); if (!root || root.hidden) return;
  var targetH = PS_HEIGHTS[psState.density] || 200;
  var thumbW = PS_THUMBS[psState.density] || 600;
  var containerW = Math.max(300, root.clientWidth - (window.innerWidth > 720 ? 52 : 0));
  var gap = 4;

  var html = '';
  if (!psState.recursive && psState.subfolders.length) {
    html += '<div class="ps-subfolders">' + psState.subfolders.map(function(sf){
      return '<a class="ps-folder-chip" href="' + psBrowseHref(sf.path) + '">' + PS_FOLDER_SVG + '<span>' + esc(sf.name) + '</span></a>';
    }).join('') + '</div>';
  }
  if (psState.otherFiles > 0) {
    var msg = C.lang === 'de'
      ? psState.otherFiles + ' weitere Dateien in diesem Ordner'
      : psState.otherFiles + ' other files in this folder';
    var sw = C.lang === 'de' ? 'Zur Listenansicht wechseln' : 'Switch to list view';
    html += '<div class="ps-info-bar"><span>' + esc(msg) + '</span>' +
      '<button type="button" class="btn-outline btn-sm" onclick="document.querySelector(\'[data-view=list]\').click()">' + esc(sw) + '</button></div>';
  }

  if (!psState.items.length && !psState.loading) {
    var emptyMsg = C.lang === 'de' ? 'Keine Fotos oder Videos in diesem Ordner.' : 'No photos or videos in this folder.';
    html += '<div class="empty-state"><p>' + esc(emptyMsg) + '</p></div>';
  } else {
    var days = [], dayMap = {};
    psState.items.forEach(function(it){
      if (!dayMap[it.day_key]) { dayMap[it.day_key] = []; days.push(it.day_key); }
      dayMap[it.day_key].push(it);
    });
    days.forEach(function(dk){
      var list = dayMap[dk];
      html += '<section class="ps-day"><h3 class="ps-day-head">' + esc(psFormatDay(dk)) + '</h3>';
      var row = [], rowAspect = 0;
      function flushRow(isLast){
        if (!row.length) return;
        var availW = containerW - gap * (row.length - 1);
        var h = isLast ? Math.min(targetH, availW / Math.max(rowAspect, 0.1)) : (availW / rowAspect);
        html += '<div class="ps-row">';
        row.forEach(function(entry){
          var it = entry.item;
          var w = Math.max(40, Math.round(h * entry.ar));
          var rh = Math.max(40, Math.round(h));
          var mediaHtml = it.kind === 'video'
            ? '<div class="ps-video-ph">▶</div><span class="ps-badge-video">▶ Video</span>'
            : '<img loading="lazy" src="/api/thumbnails/' + encodeURIComponent(it.id) + '?path=' + encodeURIComponent(it.path) + '&etag=' + encodeURIComponent(it.etag) + '&w=' + thumbW + '&h=' + thumbW + '" alt="' + esc(it.name) + '"/>';
          var favHtml = it.is_favorite ? '<span class="ps-tile-fav">★</span>' : '';
          html += '<div class="ps-tile" data-ps-id="' + esc(it.id) + '" style="width:' + w + 'px;height:' + rh + 'px">' +
            '<input type="checkbox" class="ps-tile-chk" onclick="event.stopPropagation();this.parentElement.classList.toggle(\'selected\',this.checked)"/>' +
            favHtml + mediaHtml + '</div>';
        });
        html += '</div>';
        row = []; rowAspect = 0;
      }
      list.forEach(function(it){
        var ar = (it.width && it.height) ? (it.width / it.height) : (it.kind === 'video' ? 16 / 9 : 4 / 3);
        ar = Math.max(0.4, Math.min(3.0, ar));
        row.push({ item: it, ar: ar });
        rowAspect += ar;
        if (rowAspect * targetH + gap * (row.length - 1) >= containerW) {
          flushRow(false);
        }
      });
      flushRow(true);
      html += '</section>';
    });
    if (psState.nextCursor) {
      html += '<div id="ps-sentinel" class="ps-sentinel"></div>';
    }
  }
  root.innerHTML = html;
  renderPsScrubber();

  root.querySelectorAll('.ps-tile').forEach(function(tile){
    tile.addEventListener('click', function(){
      var id = tile.dataset.psId;
      var it = psState.items.find(function(x){ return x.id === id; });
      if (it) psOpenItem(it);
    });
  });

  var sent = $('#ps-sentinel');
  if (sent && window.IntersectionObserver) {
    var io = new IntersectionObserver(function(entries){
      if (entries.some(function(e){ return e.isIntersecting; }) && psState.nextCursor) {
        io.disconnect();
        psFetchPage({ reset: false, cursor: psState.nextCursor });
      }
    }, { rootMargin: '400px' });
    io.observe(sent);
  }
}

function initPhotoStream(){
  $$('[data-ps-density]').forEach(function(b){
    b.classList.toggle('active', b.dataset.psDensity === psState.density);
  });
  if (!psState.inited) {
    psState.inited = true;
    var recChk = $('#ps-recursive');
    if (recChk) {
      recChk.addEventListener('change', function(){
        psState.recursive = !!recChk.checked;
        psFetchPage({ reset: true });
        psFetchTimeline();
      });
    }
    $$('[data-ps-density]').forEach(function(b){
      b.addEventListener('click', function(){
        psState.density = b.dataset.psDensity;
        localStorage.setItem('mokka_ps_density', psState.density);
        $$('[data-ps-density]').forEach(function(x){ x.classList.toggle('active', x.dataset.psDensity === psState.density); });
        renderPhotoStream();
      });
    });
    var root = $('#photo-stream');
    if (root && window.ResizeObserver) {
      var roTimer = null;
      new ResizeObserver(function(){
        if (root.hidden) return;
        if (roTimer) clearTimeout(roTimer);
        roTimer = setTimeout(renderPhotoStream, 120);
      }).observe(root);
    }
  }
  psFetchPage({ reset: true });
  psFetchTimeline();
}

/* ---------- Start ---------- */
var p = $('#details-panel');
if (p && localStorage.getItem('mokka_details_open') === '1') p.classList.add('open');
document.addEventListener('click', function(e){
  // Menus opened by the button sit under it again; the right-click position is cleared.
  if (!e.target.closest('.ctx-menu')) $$('.ctx-menu.at-pointer:not(.open)').forEach(resetMenu);
}, true);
initArea();
})();
