(function(){
  var cfg = window.TASKS_INIT || {};
  var tasks = cfg.tasks || [];
  var lists = cfg.lists || [];
  var lang = cfg.lang || 'de';
  var PRIO = cfg.prio || {};
  var de = lang !== 'en';
  var L = de ? {
    noAccess: 'Kein Zugriff auf Datei', remove: 'Entfernen', attach: 'Verknüpfen', unassigned: 'Niemand',
    confirmDelTask: 'Aufgabe wirklich löschen?', confirmDelList: 'Liste inklusive aller Aufgaben wirklich löschen?',
    saving: 'Speichert …', saved: 'Gespeichert', saveErr: 'Speichern fehlgeschlagen', read: 'Lesen', write: 'Bearbeiten',
    up: 'Übergeordneter Ordner', group: 'Gruppe', noShares: 'Noch mit niemandem geteilt.', today: 'Heute', tomorrow: 'Morgen',
    readOnly: 'Nur lesen'
  } : {
    noAccess: 'No access to file', remove: 'Remove', attach: 'Attach', unassigned: 'Nobody',
    confirmDelTask: 'Delete this task?', confirmDelList: 'Delete this list and all its tasks?',
    saving: 'Saving …', saved: 'Saved', saveErr: 'Could not save', read: 'Read', write: 'Edit',
    up: 'Parent folder', group: 'Group', noShares: 'Not shared with anyone yet.', today: 'Today', tomorrow: 'Tomorrow',
    readOnly: 'Read only'
  };
  var SVG = function(p, s){ return '<svg viewBox="0 0 24 24" width="' + (s || 12) + '" height="' + (s || 12) + '" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">' + p + '</svg>'; };
  var IC = {
    flag: '<path d="M4 15s1-1 4-1 5 2 8 2 4-1 4-1V3s-1 1-4 1-5-2-8-2-4 1-4 1zM4 22v-7"/>',
    cal: '<rect width="18" height="18" x="3" y="4" rx="2"/><path d="M16 2v4M8 2v4M3 10h18"/>',
    user: '<circle cx="12" cy="8" r="4"/><path d="M20 21a8 8 0 0 0-16 0"/>',
    clip: '<path d="m21.44 11.05-9.19 9.19a6 6 0 0 1-8.49-8.49l8.57-8.57A4 4 0 1 1 18 8.84l-8.59 8.57a2 2 0 0 1-2.83-2.83l8.49-8.48"/>',
    x: '<path d="M18 6 6 18M6 6l12 12"/>',
    folder: '<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z"/>',
    file: '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/>',
    up: '<path d="m18 15-6-6-6 6"/>',
    users: '<path d="M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2"/><circle cx="9" cy="7" r="4"/><path d="M22 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75"/>'
  };

  var selectedId = null, detailTags = [], detailAtts = [], editable = false;
  var saveTimer = null;

  function $(id){ return document.getElementById(id); }
  function esc(s){ return String(s == null ? '' : s).replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;').replace(/'/g,'&#39;'); }
  function linkify(raw){
    return esc(raw).replace(/(https?:\/\/[^\s<>"']+)/g, function(m){ return '<a href="' + m + '" target="_blank" rel="noopener noreferrer">' + m + '</a>'; });
  }
  function listById(id){ return lists.find(function(l){ return l.id === id; }); }
  function canWriteList(id){ var l = listById(id); return !!(l && (l.access === 'owner' || l.access === 'write')); }
  function api(url, opts){
    opts = opts || {};
    opts.credentials = 'same-origin';
    opts.headers = Object.assign({ 'Content-Type': 'application/json' }, opts.headers || {});
    return fetch(url, opts).then(function(r){
      if (!r.ok) throw new Error('HTTP ' + r.status);
      return r.status === 204 ? null : r.json();
    });
  }

  /* ---------- Dates ---------- */
  function isoToday(offset){
    var d = new Date(); d.setDate(d.getDate() + (offset || 0));
    return d.getFullYear() + '-' + String(d.getMonth() + 1).padStart(2, '0') + '-' + String(d.getDate()).padStart(2, '0');
  }
  function dueLabel(iso){
    if (iso === isoToday(0)) return L.today;
    if (iso === isoToday(1)) return L.tomorrow;
    var p = iso.split('-');
    var d = new Date(Number(p[0]), Number(p[1]) - 1, Number(p[2]));
    if (isNaN(d)) return iso;
    var opts = { day: 'numeric', month: 'short' };
    if (d.getFullYear() !== new Date().getFullYear()) opts.year = 'numeric';
    return d.toLocaleDateString(de ? 'de-DE' : 'en-US', opts);
  }
  function decorateDue(pill, done){
    var iso = pill.getAttribute('data-due'); if (!iso) return;
    var span = pill.querySelector('span'); if (span) span.textContent = dueLabel(iso);
    pill.classList.toggle('overdue', !done && iso < isoToday(0));
    pill.classList.toggle('today', !done && iso === isoToday(0));
  }
  function decorateRows(){
    document.querySelectorAll('.task-row').forEach(function(r){
      var done = r.classList.contains('done');
      r.querySelectorAll('.due-pill').forEach(function(p){ decorateDue(p, done); });
    });
  }

  /* ---------- Row rendering after changes ---------- */
  function metaHtml(t){
    var h = '';
    if (t.priority && t.priority !== 'none') h += '<span class="prio-pill prio-' + t.priority + '">' + SVG(IC.flag) + esc(PRIO[t.priority]) + '</span>';
    if (t.due_date) h += '<span class="due-pill" data-due="' + esc(t.due_date) + '">' + SVG(IC.cal) + '<span>' + esc(t.due_date) + '</span></span>';
    if (!cfg.listId) {
      var l = listById(t.list_id);
      if (l) h += '<span class="list-pill"><span class="tasks-dot" style="background:' + esc(l.color) + '"></span>' + esc(l.name) + '</span>';
    }
    (t.tags || []).forEach(function(tg){ h += '<span class="tag-chip">#' + esc(tg) + '</span>'; });
    if (t.assignee_name) h += '<span class="tag-chip">' + SVG(IC.user) + esc(t.assignee_name) + '</span>';
    (t.attachments || []).forEach(function(a){
      h += a.accessible && a.name
        ? '<span class="tag-chip">' + SVG(IC.clip) + esc(a.name) + '</span>'
        : '<span class="tag-chip muted">' + SVG(IC.clip) + esc(L.noAccess) + '</span>';
    });
    return h;
  }
  function updateRow(t){
    var row = document.querySelector('.task-row[data-id="' + t.id + '"]');
    if (!row) return;
    if (cfg.listId && t.list_id !== cfg.listId) {
      // Moved to another list: it no longer belongs to this view.
      row.remove();
      tasksCloseDetail();
      return;
    }
    row.querySelector('.task-title').textContent = t.title;
    row.querySelector('.task-meta').innerHTML = metaHtml(t);
    row.classList.toggle('done', !!t.completed);
    decorateRows();
  }

  /* ---------- Quick add ---------- */
  window.tasksQuickAdd = function(e){
    e.preventDefault();
    var form = e.target;
    var titleEl = form.querySelector('input[name="title"]');
    var listEl = form.querySelector('select[name="list_id"], input[name="list_id"]');
    var title = (titleEl.value || '').trim();
    if (!title || !listEl || !listEl.value) return;
    sessionStorage.setItem('tasks_refocus', '1');
    api('/api/tasks', { method: 'POST', body: JSON.stringify({ list_id: listEl.value, title: title }) })
      .then(function(){ window.location.reload(); })
      .catch(function(err){ alert(err.message); });
  };

  window.tasksToggleDone = function(e, taskId, checked){
    e.stopPropagation();
    api('/api/tasks/' + encodeURIComponent(taskId), { method: 'PATCH', body: JSON.stringify({ completed: !!checked }) })
      .then(function(updated){
        var i = tasks.findIndex(function(t){ return t.id === taskId; });
        if (i >= 0 && updated) tasks[i] = updated;
        var row = document.querySelector('.task-row[data-id="' + taskId + '"]');
        if (row) { row.classList.toggle('done', !!checked); decorateRows(); }
      })
      .catch(function(){ e.target.checked = !checked; });
  };

  /* ---------- Detail panel ---------- */
  function setStatus(txt, err){
    var s = $('td-status'); if (!s) return;
    s.textContent = txt || '';
    s.classList.toggle('err', !!err);
  }
  function autosize(el){ if (!el) return; el.style.height = 'auto'; el.style.height = el.scrollHeight + 'px'; }
  function renderPrio(v){
    document.querySelectorAll('#td-prio-seg .seg-btn').forEach(function(b){
      b.classList.toggle('active', b.dataset.v === v);
      b.setAttribute('aria-pressed', b.dataset.v === v ? 'true' : 'false');
      b.disabled = !editable;
    });
  }
  function currentPrio(){
    var a = document.querySelector('#td-prio-seg .seg-btn.active');
    return a ? a.dataset.v : 'none';
  }
  function renderDetailTags(){
    var box = $('td-tags-list'); if (!box) return;
    box.innerHTML = detailTags.map(function(t, i){
      var rm = editable ? '<button type="button" onclick="tasksRemoveTag(' + i + ')" aria-label="' + esc(L.remove) + ': ' + esc(t) + '">' + SVG(IC.x, 11) + '</button>' : '';
      return '<span class="tag-chip">#' + esc(t) + rm + '</span>';
    }).join('');
  }
  function renderDetailAtts(){
    var box = $('td-att-list'); if (!box) return;
    box.innerHTML = detailAtts.map(function(a, i){
      var label;
      if (a.accessible && a.name && a.path) {
        var href = a.kind === 'directory'
          ? '/browse/' + a.path.replace(/^\/+/, '').split('/').map(encodeURIComponent).join('/')
          : '/preview/' + encodeURIComponent(a.node_id) + '?path=' + encodeURIComponent(a.path);
        label = '<a href="' + href + '">' + esc(a.name) + '</a>';
      } else {
        label = '<span class="muted">' + esc(L.noAccess) + '</span>';
      }
      var rm = editable ? '<button type="button" class="icon-btn" onclick="tasksRemoveAtt(' + i + ')" title="' + esc(L.remove) + '" aria-label="' + esc(L.remove) + '">' + SVG(IC.x, 14) + '</button>' : '';
      return '<div class="task-att-item">' + SVG(a.kind === 'directory' ? IC.folder : IC.file, 15) + label + rm + '</div>';
    }).join('');
  }
  function renderDescPreview(){
    var v = $('td-desc').value || '';
    var pv = $('td-desc-preview');
    var hasLink = /https?:\/\//.test(v);
    pv.hidden = !hasLink;
    pv.innerHTML = hasLink ? linkify(v) : '';
  }
  function loadAssignees(listId, currentId){
    var sel = $('td-assignee'); if (!sel) return;
    sel.innerHTML = '<option value="">' + esc(L.unassigned) + '</option>';
    api('/api/tasks/lists/' + encodeURIComponent(listId) + '/assignees').then(function(users){
      (users || []).forEach(function(u){
        var o = document.createElement('option');
        o.value = u.user_id;
        o.textContent = u.display_name || u.username;
        if (u.user_id === currentId) o.selected = true;
        sel.appendChild(o);
      });
    }).catch(function(){});
  }

  window.tasksSelect = function(taskId){
    flushSave();
    var t = tasks.find(function(x){ return x.id === taskId; });
    if (!t) return;
    selectedId = taskId;
    document.querySelectorAll('.task-row').forEach(function(r){ r.classList.toggle('selected', r.dataset.id === taskId); });
    $('tasks-shell').classList.add('has-detail');
    editable = canWriteList(t.list_id);

    $('td-title').value = t.title || '';
    $('td-desc').value = t.description || '';
    $('td-list').value = t.list_id;
    $('td-due').value = t.due_date || '';
    detailTags = (t.tags || []).slice();
    detailAtts = (t.attachments || []).slice();
    renderPrio(t.priority || 'none');
    renderDetailTags();
    renderDetailAtts();
    renderDescPreview();
    loadAssignees(t.list_id, t.assignee_id || '');
    ['td-title','td-desc','td-list','td-due','td-assignee','td-tag-input','td-del-btn','td-attach-btn'].forEach(function(id){
      var el = $(id); if (el) el.disabled = !editable;
    });
    var tagInput = $('td-tag-input'); if (tagInput) tagInput.hidden = !editable;
    $('td-attach-btn').hidden = !editable;
    setStatus(editable ? '' : L.readOnly);
    autosize($('td-title'));
    if (window.innerWidth <= 1100) $('task-detail').scrollIntoView({ behavior: 'smooth', block: 'start' });
  };

  window.tasksCloseDetail = function(){
    flushSave();
    selectedId = null;
    $('tasks-shell').classList.remove('has-detail');
    document.querySelectorAll('.task-row.selected').forEach(function(r){ r.classList.remove('selected'); });
  };

  function collectBody(){
    var due = $('td-due').value.trim();
    var asg = $('td-assignee').value.trim();
    return {
      title: $('td-title').value.trim(),
      description: $('td-desc').value,
      list_id: $('td-list').value,
      priority: currentPrio(),
      due_date: due || null,
      assignee_id: asg || null,
      tags: detailTags,
      attachments: detailAtts.map(function(a){ return a.node_id; })
    };
  }
  function saveNow(){
    saveTimer = null;
    if (!selectedId || !editable) return;
    var body = collectBody();
    if (!body.title) return;
    var id = selectedId;
    setStatus(L.saving);
    api('/api/tasks/' + encodeURIComponent(id), { method: 'PATCH', body: JSON.stringify(body) })
      .then(function(updated){
        if (!updated) return;
        var i = tasks.findIndex(function(t){ return t.id === id; });
        if (i >= 0) tasks[i] = updated;
        updateRow(updated);
        if (id === selectedId) setStatus(L.saved);
      })
      .catch(function(){ setStatus(L.saveErr, true); });
  }
  function scheduleSave(delay){
    if (!editable) return;
    setStatus(L.saving);
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(saveNow, delay == null ? 600 : delay);
  }
  function flushSave(){ if (saveTimer) { clearTimeout(saveTimer); saveNow(); } }
  window.addEventListener('beforeunload', flushSave);

  window.tasksAddTag = function(){
    var inp = $('td-tag-input');
    var v = (inp.value || '').trim().replace(/^#/, '');
    if (!v) return;
    if (!detailTags.some(function(x){ return x.toLowerCase() === v.toLowerCase(); })) {
      detailTags.push(v);
      renderDetailTags();
      scheduleSave(0);
    }
    inp.value = '';
  };
  window.tasksRemoveTag = function(i){ detailTags.splice(i, 1); renderDetailTags(); scheduleSave(0); };
  window.tasksRemoveAtt = function(i){ detailAtts.splice(i, 1); renderDetailAtts(); scheduleSave(0); };

  window.tasksDeleteSelected = function(){
    if (!selectedId || !confirm(L.confirmDelTask)) return;
    if (saveTimer) { clearTimeout(saveTimer); saveTimer = null; }
    api('/api/tasks/' + encodeURIComponent(selectedId), { method: 'DELETE' })
      .then(function(){ window.location.reload(); })
      .catch(function(err){ alert(err.message); });
  };

  /* ---------- Lists ---------- */
  function pickColor(c){
    $('tl-color').value = c;
    document.querySelectorAll('#tl-swatches .color-swatch').forEach(function(s){
      s.classList.toggle('active', s.dataset.color.toLowerCase() === String(c).toLowerCase());
    });
  }
  function openListModal(id, name, color){
    $('tl-id').value = id || '';
    $('tl-name').value = name || '';
    pickColor(color || '#3EE6B0');
    $('m-task-list').classList.add('open');
    setTimeout(function(){ $('tl-name').focus(); }, 30);
  }
  window.tasksOpenNewList = function(){ openListModal('', '', '#3EE6B0'); };
  window.tasksOpenEditList = function(id, name, color){ if (typeof closeCtxMenus === 'function') closeCtxMenus(); openListModal(id, name, color); };
  window.tasksSaveList = function(e){
    e.preventDefault();
    var id = $('tl-id').value;
    var name = $('tl-name').value.trim();
    if (!name) return;
    var url = id ? '/api/tasks/lists/' + encodeURIComponent(id) : '/api/tasks/lists';
    api(url, { method: id ? 'PATCH' : 'POST', body: JSON.stringify({ name: name, color: $('tl-color').value }) })
      .then(function(l){ window.location.href = '/tasks/list/' + encodeURIComponent(l.id); })
      .catch(function(err){ alert(err.message); });
  };
  window.tasksDeleteList = function(id){
    if (!confirm(L.confirmDelList)) return;
    api('/api/tasks/lists/' + encodeURIComponent(id), { method: 'DELETE' })
      .then(function(){ window.location.href = '/tasks'; })
      .catch(function(err){ alert(err.message); });
  };

  /* ---------- Sharing ---------- */
  window.tasksOpenShare = function(listId){
    $('ts-list-id').value = listId;
    $('m-task-share').classList.add('open');
    Promise.all([
      api('/api/tasks/lists/' + encodeURIComponent(listId) + '/shares'),
      api('/api/share-targets')
    ]).then(function(res){
      var sh = res[0] || { shares: [] };
      var tg = res[1] || { users: [], groups: [] };
      var sel = $('ts-target');
      sel.innerHTML = '';
      (tg.users || []).forEach(function(u){
        var o = document.createElement('option');
        o.value = 'user:' + u.id;
        o.textContent = (u.display_name || u.username) + ' (@' + u.username + ')';
        sel.appendChild(o);
      });
      (tg.groups || []).forEach(function(g){
        var o = document.createElement('option');
        o.value = 'group:' + g.id;
        o.textContent = L.group + ': ' + g.name;
        sel.appendChild(o);
      });
      var shares = sh.shares || [];
      $('ts-shares-list').innerHTML = shares.length ? shares.map(function(s){
        var p = s.perm === 'write' ? L.write : L.read;
        return '<div class="task-picker-row"><span>' + SVG(IC.users, 15) + esc(s.target_name) + ' · <span class="muted">' + esc(p) + '</span></span>' +
          '<button type="button" class="btn-outline btn-sm" onclick="tasksDeleteShare(\'' + esc(listId) + '\',\'' + esc(s.id) + '\')">' + esc(L.remove) + '</button></div>';
      }).join('') : '<div class="hint" style="padding:.4rem .55rem">' + esc(L.noShares) + '</div>';
    }).catch(function(err){ alert(err.message); });
  };
  window.tasksAddShare = function(e){
    e.preventDefault();
    var listId = $('ts-list-id').value;
    var parts = ($('ts-target').value || '').split(':');
    if (parts.length < 2) return;
    api('/api/tasks/lists/' + encodeURIComponent(listId) + '/shares', {
      method: 'POST',
      body: JSON.stringify({ target_kind: parts[0], target_id: parts.slice(1).join(':'), perm: $('ts-perm').value })
    }).then(function(){ tasksOpenShare(listId); }).catch(function(err){ alert(err.message); });
  };
  window.tasksDeleteShare = function(listId, shareId){
    api('/api/tasks/lists/' + encodeURIComponent(listId) + '/shares/' + encodeURIComponent(shareId), { method: 'DELETE' })
      .then(function(){ tasksOpenShare(listId); })
      .catch(function(err){ alert(err.message); });
  };

  /* ---------- Drive picker ---------- */
  window.tasksOpenDrivePicker = function(){ $('m-task-drive').classList.add('open'); loadPickerPath('/'); };
  function loadPickerPath(path){
    var cur = path || '/';
    $('tdp-path').textContent = cur;
    fetch('/api/children?path=' + encodeURIComponent(cur), { credentials: 'same-origin' })
      .then(function(r){ return r.json(); })
      .then(function(entries){
        var rows = [];
        if (cur !== '/') {
          var parent = cur.replace(/\/[^\/]+\/?$/, '') || '/';
          rows.push('<div class="task-picker-row"><a href="#" data-go="' + esc(parent) + '">' + SVG(IC.up, 15) + esc(L.up) + '</a></div>');
        }
        (entries || []).forEach(function(en){
          var name = en.is_dir
            ? '<a href="#" data-go="' + esc(en.path) + '">' + SVG(IC.folder, 15) + esc(en.name) + '</a>'
            : '<span>' + SVG(IC.file, 15) + esc(en.name) + '</span>';
          var btn = en.id
            ? '<button type="button" class="btn-outline btn-sm" data-attach="' + esc(en.id) + '" data-name="' + esc(en.name) + '" data-path="' + esc(en.path) + '" data-dir="' + (en.is_dir ? '1' : '') + '">' + esc(L.attach) + '</button>'
            : '';
          rows.push('<div class="task-picker-row">' + name + btn + '</div>');
        });
        $('tdp-list').innerHTML = rows.join('');
      });
  }
  $('tdp-list') && $('tdp-list').addEventListener('click', function(e){
    var go = e.target.closest('[data-go]');
    if (go) { e.preventDefault(); loadPickerPath(go.getAttribute('data-go')); return; }
    var b = e.target.closest('[data-attach]');
    if (!b) return;
    var id = b.getAttribute('data-attach');
    if (!detailAtts.some(function(a){ return a.node_id === id; })) {
      detailAtts.push({ node_id: id, accessible: true, name: b.getAttribute('data-name'), path: b.getAttribute('data-path'), kind: b.getAttribute('data-dir') ? 'directory' : 'file' });
      renderDetailAtts();
      scheduleSave(0);
    }
    $('m-task-drive').classList.remove('open');
  });

  window.tasksCloseModals = function(){
    document.querySelectorAll('.modal-backdrop.open').forEach(function(m){ m.classList.remove('open'); });
  };

  /* ---------- Wiring ---------- */
  var title = $('td-title');
  if (title) {
    title.addEventListener('input', function(){ autosize(title); scheduleSave(); });
    title.addEventListener('keydown', function(e){ if (e.key === 'Enter') { e.preventDefault(); title.blur(); flushSave(); } });
  }
  var desc = $('td-desc');
  if (desc) desc.addEventListener('input', function(){ renderDescPreview(); scheduleSave(); });
  ['td-list', 'td-due', 'td-assignee'].forEach(function(id){
    var el = $(id); if (el) el.addEventListener('change', function(){
      if (id === 'td-list') loadAssignees(el.value, $('td-assignee').value);
      scheduleSave(0);
    });
  });
  document.querySelectorAll('#td-prio-seg .seg-btn').forEach(function(b){
    b.addEventListener('click', function(){ if (!editable) return; renderPrio(b.dataset.v); scheduleSave(0); });
  });
  var tagInput = $('td-tag-input');
  if (tagInput) {
    tagInput.addEventListener('keydown', function(e){ if (e.key === 'Enter' || e.key === ',') { e.preventDefault(); tasksAddTag(); } });
    tagInput.addEventListener('change', function(){ if (tagInput.value.trim()) tasksAddTag(); });
  }
  document.querySelectorAll('#tl-swatches .color-swatch').forEach(function(s){
    s.addEventListener('click', function(){ pickColor(s.dataset.color); });
  });
  document.addEventListener('keydown', function(e){
    if (e.key !== 'Escape') return;
    if (document.querySelector('.modal-backdrop.open')) tasksCloseModals();
    else if (selectedId) tasksCloseDetail();
  });

  // Filters apply at once: selects and the switch on change, the search after a short pause.
  var filters = $('tasks-filters');
  if (filters) {
    filters.addEventListener('change', function(e){ if (e.target.name !== 'q') filters.submit(); });
    var q = filters.querySelector('input[name="q"]'), qTimer = null;
    if (q) q.addEventListener('input', function(){
      if (qTimer) clearTimeout(qTimer);
      qTimer = setTimeout(function(){ sessionStorage.setItem('tasks_refocus_q', '1'); filters.submit(); }, 450);
    });
    if (q && sessionStorage.getItem('tasks_refocus_q')) {
      sessionStorage.removeItem('tasks_refocus_q');
      q.focus(); q.setSelectionRange(q.value.length, q.value.length);
    }
  }
  if (sessionStorage.getItem('tasks_refocus')) {
    sessionStorage.removeItem('tasks_refocus');
    var qa = document.querySelector('.tasks-quickadd input[name="title"]');
    if (qa) qa.focus();
  }
  decorateRows();
})();
