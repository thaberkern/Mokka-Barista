(function(){
  var cfg = window.TASKS_INIT || {};
  var tasks = cfg.tasks || [];
  var lists = cfg.lists || [];
  var allTags = cfg.tags || [];
  var lang = cfg.lang || 'de';
  var L = lang === 'en' ? {
    noAccess: 'No access to file',
    remove: 'Remove',
    open: 'Open',
    attach: 'Attach',
    unassigned: 'Unassigned',
    confirmDelTask: 'Delete this task?',
    confirmDelList: 'Delete this list and all its tasks?',
    saved: 'Saved',
    read: 'Read',
    write: 'Edit',
    parent: '.. (Up)',
    empty: 'No tasks in this view.'
  } : {
    noAccess: 'Kein Zugriff auf Datei',
    remove: 'Entfernen',
    open: 'Öffnen',
    attach: 'Verknüpfen',
    unassigned: 'Nicht zugewiesen',
    confirmDelTask: 'Aufgabe wirklich löschen?',
    confirmDelList: 'Liste inklusive aller Aufgaben wirklich löschen?',
    saved: 'Gespeichert',
    read: 'Lesen',
    write: 'Bearbeiten',
    parent: '.. (Hoch)',
    empty: 'Keine Aufgaben in dieser Ansicht.'
  };

  var selectedId = null;
  var detailTags = [];
  var detailAtts = [];
  var pickerPath = '/';

  function esc(s){
    return String(s || '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
  }

  function linkify(raw){
    var escaped = esc(raw);
    return escaped.replace(/(https?:\/\/[^\s<>"']+)/g, function(m){
      return '<a href="' + m + '" target="_blank" rel="noopener noreferrer">' + m + '</a>';
    });
  }

  function listById(id){
    return lists.find(function(l){ return l.id === id; });
  }

  function canWriteList(listId){
    var l = listById(listId);
    return !!(l && (l.access === 'owner' || l.access === 'write'));
  }

  function api(url, opts){
    opts = opts || {};
    opts.credentials = 'same-origin';
    opts.headers = Object.assign({ 'Content-Type': 'application/json' }, opts.headers || {});
    return fetch(url, opts).then(function(r){
      if (!r.ok) throw new Error('HTTP ' + r.status);
      if (r.status === 204) return null;
      return r.json();
    });
  }

  window.tasksQuickAdd = function(e){
    e.preventDefault();
    var form = e.target;
    var titleEl = form.querySelector('input[name="title"]');
    var listEl = form.querySelector('select[name="list_id"], input[name="list_id"]');
    var title = (titleEl.value || '').trim();
    var listId = listEl ? listEl.value : '';
    if (!title || !listId) return;
    api('/api/tasks', {
      method: 'POST',
      body: JSON.stringify({ list_id: listId, title: title })
    }).then(function(){
      window.location.reload();
    }).catch(function(err){
      alert(err.message);
    });
  };

  window.tasksToggleDone = function(e, taskId, checked){
    e.stopPropagation();
    api('/api/tasks/' + encodeURIComponent(taskId), {
      method: 'PATCH',
      body: JSON.stringify({ completed: !!checked })
    }).then(function(updated){
      var idx = tasks.findIndex(function(t){ return t.id === taskId; });
      if (idx >= 0) tasks[idx] = updated;
      var row = document.querySelector('.task-row[data-id="' + taskId + '"]');
      if (row) row.classList.toggle('done', !!checked);
    }).catch(function(){
      e.target.checked = !checked;
    });
  };

  function renderDetailTags(editable){
    var box = document.getElementById('td-tags-list');
    if (!box) return;
    box.innerHTML = detailTags.map(function(t, i){
      var rm = editable ? '<button type="button" onclick="tasksRemoveTag(' + i + ')" aria-label="' + L.remove + '">&times;</button>' : '';
      return '<span class="tag-chip">' + esc(t) + rm + '</span>';
    }).join('');
  }

  function renderDetailAtts(editable){
    var box = document.getElementById('td-att-list');
    if (!box) return;
    if (!detailAtts.length) {
      box.innerHTML = '';
      return;
    }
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
      var rm = editable ? '<button type="button" class="icon-btn" onclick="tasksRemoveAtt(' + i + ')" title="' + L.remove + '">&times;</button>' : '';
      return '<div class="task-att-item">' + label + rm + '</div>';
    }).join('');
  }

  function loadAssignees(listId, currentId){
    var sel = document.getElementById('td-assignee');
    if (!sel) return;
    sel.innerHTML = '<option value="">' + esc(L.unassigned) + '</option>';
    api('/api/tasks/lists/' + encodeURIComponent(listId) + '/assignees').then(function(users){
      (users || []).forEach(function(u){
        var opt = document.createElement('option');
        opt.value = u.user_id;
        opt.textContent = u.display_name || u.username;
        if (u.user_id === currentId) opt.selected = true;
        sel.appendChild(opt);
      });
    }).catch(function(){});
  }

  window.tasksSelect = function(taskId){
    var t = tasks.find(function(x){ return x.id === taskId; });
    if (!t) return;
    selectedId = taskId;
    document.querySelectorAll('.task-row').forEach(function(r){
      r.classList.toggle('selected', r.dataset.id === taskId);
    });
    var shell = document.getElementById('tasks-shell');
    if (shell) shell.classList.add('has-detail');
    var editable = canWriteList(t.list_id);

    document.getElementById('td-title').value = t.title || '';
    document.getElementById('td-desc').value = t.description || '';
    document.getElementById('td-desc-preview').innerHTML = linkify(t.description || '');
    document.getElementById('td-list').value = t.list_id;
    document.getElementById('td-prio').value = t.priority || 'none';
    document.getElementById('td-due').value = t.due_date || '';
    detailTags = (t.tags || []).slice();
    detailAtts = (t.attachments || []).slice();
    renderDetailTags(editable);
    renderDetailAtts(editable);
    loadAssignees(t.list_id, t.assignee_id || '');

    ['td-title','td-desc','td-list','td-prio','td-due','td-assignee','td-tag-input','td-save-btn','td-del-btn','td-attach-btn'].forEach(function(id){
      var el = document.getElementById(id);
      if (el) el.disabled = !editable;
    });
  };

  window.tasksCloseDetail = function(){
    selectedId = null;
    var shell = document.getElementById('tasks-shell');
    if (shell) shell.classList.remove('has-detail');
    document.querySelectorAll('.task-row.selected').forEach(function(r){ r.classList.remove('selected'); });
  };

  window.tasksAddTag = function(){
    var inp = document.getElementById('td-tag-input');
    var v = (inp.value || '').trim();
    if (!v) return;
    if (!detailTags.some(function(x){ return x.toLowerCase() === v.toLowerCase(); })) {
      detailTags.push(v);
      renderDetailTags(true);
    }
    inp.value = '';
  };

  window.tasksRemoveTag = function(i){
    detailTags.splice(i, 1);
    renderDetailTags(true);
  };

  window.tasksRemoveAtt = function(i){
    detailAtts.splice(i, 1);
    renderDetailAtts(true);
  };

  window.tasksSaveDetail = function(e){
    e.preventDefault();
    if (!selectedId) return;
    var dueVal = document.getElementById('td-due').value.trim();
    var asgVal = document.getElementById('td-assignee').value.trim();
    var body = {
      title: document.getElementById('td-title').value,
      description: document.getElementById('td-desc').value,
      list_id: document.getElementById('td-list').value,
      priority: document.getElementById('td-prio').value,
      due_date: dueVal ? dueVal : null,
      assignee_id: asgVal ? asgVal : null,
      tags: detailTags,
      attachments: detailAtts.map(function(a){ return a.node_id; })
    };
    api('/api/tasks/' + encodeURIComponent(selectedId), {
      method: 'PATCH',
      body: JSON.stringify(body)
    }).then(function(){
      window.location.reload();
    }).catch(function(err){
      alert(err.message);
    });
  };

  window.tasksDeleteSelected = function(){
    if (!selectedId || !confirm(L.confirmDelTask)) return;
    api('/api/tasks/' + encodeURIComponent(selectedId), { method: 'DELETE' })
      .then(function(){ window.location.reload(); })
      .catch(function(err){ alert(err.message); });
  };

  window.tasksOpenNewList = function(){
    var m = document.getElementById('m-task-list');
    document.getElementById('tl-id').value = '';
    document.getElementById('tl-name').value = '';
    document.getElementById('tl-color').value = '#3EE6B0';
    m.classList.add('open');
  };

  window.tasksOpenEditList = function(id, name, color){
    var m = document.getElementById('m-task-list');
    document.getElementById('tl-id').value = id;
    document.getElementById('tl-name').value = name;
    document.getElementById('tl-color').value = color || '#3EE6B0';
    m.classList.add('open');
  };

  window.tasksSaveList = function(e){
    e.preventDefault();
    var id = document.getElementById('tl-id').value;
    var name = document.getElementById('tl-name').value.trim();
    var color = document.getElementById('tl-color').value;
    if (!name) return;
    var url = id ? '/api/tasks/lists/' + encodeURIComponent(id) : '/api/tasks/lists';
    var method = id ? 'PATCH' : 'POST';
    api(url, { method: method, body: JSON.stringify({ name: name, color: color }) })
      .then(function(l){
        window.location.href = '/tasks/list/' + encodeURIComponent(l.id);
      })
      .catch(function(err){ alert(err.message); });
  };

  window.tasksDeleteList = function(id){
    if (!confirm(L.confirmDelList)) return;
    api('/api/tasks/lists/' + encodeURIComponent(id), { method: 'DELETE' })
      .then(function(){ window.location.href = '/tasks'; })
      .catch(function(err){ alert(err.message); });
  };

  window.tasksOpenShare = function(listId){
    var m = document.getElementById('m-task-share');
    document.getElementById('ts-list-id').value = listId;
    m.classList.add('open');
    Promise.all([
      api('/api/tasks/lists/' + encodeURIComponent(listId) + '/shares'),
      api('/api/share-targets')
    ]).then(function(res){
      var sh = res[0] || { shares: [] };
      var tg = res[1] || { users: [], groups: [] };
      var sel = document.getElementById('ts-target');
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
        o.textContent = '[Group] ' + g.name;
        sel.appendChild(o);
      });
      var box = document.getElementById('ts-shares-list');
      box.innerHTML = (sh.shares || []).map(function(s){
        var p = s.perm === 'write' ? L.write : L.read;
        return '<div class="task-picker-row"><span>' + esc(s.target_name) + ' · ' + esc(p) + '</span>' +
          '<button type="button" class="btn-outline btn-sm" onclick="tasksDeleteShare(\'' + esc(listId) + '\',\'' + esc(s.id) + '\')">' + esc(L.remove) + '</button></div>';
      }).join('');
    }).catch(function(err){ alert(err.message); });
  };

  window.tasksAddShare = function(e){
    e.preventDefault();
    var listId = document.getElementById('ts-list-id').value;
    var val = document.getElementById('ts-target').value || '';
    var parts = val.split(':');
    if (parts.length < 2) return;
    var perm = document.getElementById('ts-perm').value;
    api('/api/tasks/lists/' + encodeURIComponent(listId) + '/shares', {
      method: 'POST',
      body: JSON.stringify({ target_kind: parts[0], target_id: parts.slice(1).join(':'), perm: perm })
    }).then(function(){ tasksOpenShare(listId); })
      .catch(function(err){ alert(err.message); });
  };

  window.tasksDeleteShare = function(listId, shareId){
    api('/api/tasks/lists/' + encodeURIComponent(listId) + '/shares/' + encodeURIComponent(shareId), { method: 'DELETE' })
      .then(function(){ tasksOpenShare(listId); })
      .catch(function(err){ alert(err.message); });
  };

  window.tasksOpenDrivePicker = function(){
    var m = document.getElementById('m-task-drive');
    m.classList.add('open');
    loadPickerPath('/');
  };

  function loadPickerPath(path){
    pickerPath = path || '/';
    document.getElementById('tdp-path').textContent = pickerPath;
    fetch('/api/children?path=' + encodeURIComponent(pickerPath), { credentials: 'same-origin' })
      .then(function(r){ return r.json(); })
      .then(function(entries){
        var box = document.getElementById('tdp-list');
        var rows = [];
        if (pickerPath !== '/') {
          var parent = pickerPath.replace(/\/[^\/]+\/?$/, '') || '/';
          rows.push('<div class="task-picker-row"><a href="#" onclick="tasksPickerGo(\'' + esc(parent) + '\');return false;">' + esc(L.parent) + '</a></div>');
        }
        (entries || []).forEach(function(en){
          var nameHtml = en.is_dir
            ? '<a href="#" onclick="tasksPickerGo(\'' + esc(en.path) + '\');return false;">📁 ' + esc(en.name) + '</a>'
            : '<span>📄 ' + esc(en.name) + '</span>';
          var btn = en.id
            ? '<button type="button" class="btn-outline btn-sm" onclick="tasksAttachNode(\'' + esc(en.id) + '\',\'' + esc(en.name) + '\',\'' + esc(en.path) + '\',' + (en.is_dir ? 'true' : 'false') + ')">' + esc(L.attach) + '</button>'
            : '';
          rows.push('<div class="task-picker-row">' + nameHtml + btn + '</div>');
        });
        box.innerHTML = rows.join('');
      });
  }

  window.tasksPickerGo = function(p){ loadPickerPath(p); };

  window.tasksAttachNode = function(id, name, path, isDir){
    if (!detailAtts.some(function(a){ return a.node_id === id; })) {
      detailAtts.push({
        node_id: id,
        accessible: true,
        name: name,
        path: path,
        kind: isDir ? 'directory' : 'file'
      });
      renderDetailAtts(true);
    }
    document.getElementById('m-task-drive').classList.remove('open');
  };

  window.tasksCloseModals = function(){
    document.querySelectorAll('.modal-backdrop.open').forEach(function(m){ m.classList.remove('open'); });
  };

  var descEl = document.getElementById('td-desc');
  if (descEl) {
    descEl.addEventListener('input', function(){
      document.getElementById('td-desc-preview').innerHTML = linkify(descEl.value);
    });
  }
})();
