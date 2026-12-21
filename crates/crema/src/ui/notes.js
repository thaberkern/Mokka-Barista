(function(){
  var cfg = window.NOTES_INIT || {};
  var active = cfg.activeNote || null;
  var lang = cfg.lang || 'de';
  var L = lang === 'en' ? {
    saving: 'Saving…',
    saved: 'Saved',
    err: 'Save error',
    confirmTrash: 'Move note to Recently Deleted?',
    confirmPurge: 'Permanently delete this note?',
    confirmDelFolder: 'Delete folder? Notes inside will move to All Notes.',
    exported: 'Saved to Files: ',
    exportDenied: 'You cannot write to this location in Files.',
    exportMissing: 'The target folder does not exist.',
    group: 'Group',
    noShares: 'Not shared with anyone yet.',
    read: 'Read',
    write: 'Edit',
    remove: 'Remove'
  } : {
    saving: 'Speichert…',
    saved: 'Gespeichert',
    err: 'Speicherfehler',
    confirmTrash: 'Notiz in „Zuletzt gelöscht“ verschieben?',
    confirmPurge: 'Notiz endgültig löschen?',
    confirmDelFolder: 'Ordner löschen? Enthaltene Notizen bleiben unter „Alle Notizen“ erhalten.',
    exported: 'In Dateien gespeichert: ',
    exportDenied: 'An diesem Ort in Dateien darfst du nicht schreiben.',
    exportMissing: 'Der Zielordner existiert nicht.',
    group: 'Gruppe',
    noShares: 'Noch mit niemandem geteilt.',
    read: 'Lesen',
    write: 'Bearbeiten',
    remove: 'Entfernen'
  };

  var version = active ? active.summary.version : 0;
  var saveTimer = null;

  function esc(s){
    return String(s || '').replace(/&/g,'&amp;').replace(/</g,'&lt;').replace(/>/g,'&gt;').replace(/"/g,'&quot;');
  }

  function safeUrl(u){
    var t = String(u || '').trim();
    if (t.startsWith('http://') || t.startsWith('https://') || t.startsWith('mailto:') || t.startsWith('/api/notes/assets/')) {
      return t;
    }
    return '';
  }

  function inlineMd(src){
    var out = '', i = 0;
    while (i < src.length) {
      var rest = src.slice(i), m;
      if ((m = rest.match(/^!\[([^\]\[]*)\]\(([^)]*)\)/))) {
        var iu = safeUrl(m[2]);
        if (iu) out += '<img src="' + esc(iu) + '" alt="' + esc(m[1]) + '" loading="lazy"/>';
        i += m[0].length; continue;
      }
      if ((m = rest.match(/^\[([^\]\[]*)\]\(([^)]*)\)/))) {
        var lu = safeUrl(m[2]);
        out += lu ? '<a href="' + esc(lu) + '" target="_blank" rel="noopener noreferrer">' + esc(m[1]) + '</a>' : esc(m[1]);
        i += m[0].length; continue;
      }
      if ((m = rest.match(/^`([^`]+)`/))) { out += '<code>' + esc(m[1]) + '</code>'; i += m[0].length; continue; }
      if ((m = rest.match(/^\*\*(.+?)\*\*/))) { out += '<strong>' + inlineMd(m[1]) + '</strong>'; i += m[0].length; continue; }
      if ((m = rest.match(/^\*([^* ][^*]*)\*/))) { out += '<em>' + inlineMd(m[1]) + '</em>'; i += m[0].length; continue; }
      out += esc(src[i]); i += 1;
    }
    return out;
  }

  function renderMd(md){
    var lines = String(md || '').split('\n');
    var out = [], inCode = false, codeBuf = [], list = null;
    function closeList(){ if (list) { out.push(list === 'ol' ? '</ol>' : '</ul>'); list = null; } }
    function openList(kind){
      if (list === kind) return;
      closeList();
      out.push(kind === 'ol' ? '<ol>' : (kind === 'check' ? '<ul class="checklist">' : '<ul>'));
      list = kind;
    }
    for (var i = 0; i < lines.length; i++) {
      var line = lines[i], t = line.trim(), m;
      if (t.indexOf('```') === 0) {
        if (!inCode) { closeList(); inCode = true; codeBuf = []; }
        else { inCode = false; out.push('<pre><code>' + esc(codeBuf.join('\n')) + '</code></pre>'); }
        continue;
      }
      if (inCode) { codeBuf.push(line); continue; }
      if ((m = t.match(/^[-*] \[([ xX])\] (.*)$/))) {
        openList('check');
        var done = m[1] !== ' ';
        out.push('<li class="check-item"><input type="checkbox" ' + (done ? 'checked ' : '') + (readOnly() ? 'disabled ' : '') +
          'onchange="notesToggleCheck(' + i + ',this.checked)"/><span>' + inlineMd(m[2]) + '</span></li>');
        continue;
      }
      if ((m = t.match(/^[-*] (.*)$/))) { openList('ul'); out.push('<li>' + inlineMd(m[1]) + '</li>'); continue; }
      if ((m = t.match(/^\d{1,4}\. (.*)$/))) { openList('ol'); out.push('<li>' + inlineMd(m[1]) + '</li>'); continue; }
      closeList();
      if (t === '') continue;
      if ((m = t.match(/^(#{1,4}) (.*)$/))) { var lv = m[1].length; out.push('<h' + lv + '>' + inlineMd(m[2]) + '</h' + lv + '>'); continue; }
      if ((m = t.match(/^>\s?(.*)$/))) { out.push('<blockquote>' + inlineMd(m[1]) + '</blockquote>'); continue; }
      if (t === '---' || t === '***') { out.push('<hr/>'); continue; }
      out.push('<p>' + inlineMd(t) + '</p>');
    }
    if (inCode) out.push('<pre><code>' + esc(codeBuf.join('\n')) + '</code></pre>');
    closeList();
    return out.join('');
  }

  function readOnly(){
    var ta = document.getElementById('ne-content');
    return !ta || ta.readOnly;
  }

  function api(url, opts){
    opts = opts || {};
    opts.credentials = 'same-origin';
    if (!opts.rawBody) {
      opts.headers = Object.assign({ 'Content-Type': 'application/json' }, opts.headers || {});
    }
    return fetch(url, opts);
  }

  function setStatus(txt, err){
    var el = document.getElementById('ne-status');
    if (!el) return;
    el.textContent = txt;
    el.classList.toggle('err', !!err);
  }

  function updatePreview(){
    var ta = document.getElementById('ne-content');
    var pv = document.getElementById('ne-preview');
    if (ta && pv) pv.innerHTML = renderMd(ta.value);
  }

  function effectiveMode(mode){
    if (mode === 'split' && window.innerWidth <= 1100) return 'edit';
    return mode;
  }
  window.notesSetMode = function(mode, keep){
    var ws = document.getElementById('ne-workspace');
    if (!ws) return;
    if (!keep) localStorage.setItem('mokka_notes_mode', mode);
    var eff = effectiveMode(mode);
    ws.classList.remove('mode-preview', 'mode-edit', 'mode-split');
    ws.classList.add('mode-' + eff);
    document.querySelectorAll('.notes-editor-bar .seg-btn').forEach(function(b){
      var on = b.dataset.mode === eff;
      b.classList.toggle('active', on);
      b.setAttribute('aria-pressed', on ? 'true' : 'false');
    });
    if (eff !== 'edit') updatePreview();
  };

  window.notesScheduleSave = function(){
    updatePreview();
    if (!active) return;
    setStatus(L.saving);
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = setTimeout(notesSaveNow, 650);
  };

  function notesSaveNow(){
    if (!active) return;
    var ta = document.getElementById('ne-content');
    var fSel = document.getElementById('ne-folder');
    var body = {
      content: ta ? ta.value : '',
      folder_id: fSel ? (fSel.value || null) : null,
      expected_version: version
    };
    api('/api/notes/' + encodeURIComponent(active.summary.id), {
      method: 'PUT',
      body: JSON.stringify(body)
    }).then(function(r){
      if (r.status === 409) {
        var cb = document.getElementById('ne-conflict');
        if (cb) cb.classList.add('open');
        setStatus(L.err, true);
        return null;
      }
      if (!r.ok) throw new Error('HTTP ' + r.status);
      return r.json();
    }).then(function(updated){
      if (!updated) return;
      version = updated.summary.version;
      active = updated;
      setStatus(L.saved);
      var cb = document.getElementById('ne-conflict');
      if (cb) cb.classList.remove('open');
    }).catch(function(){
      setStatus(L.err, true);
    });
  }

  window.notesSaveAsCopy = function(){
    var ta = document.getElementById('ne-content');
    api('/api/notes', {
      method: 'POST',
      body: JSON.stringify({ content: ta ? ta.value : '' })
    }).then(function(r){ return r.json(); }).then(function(n){
      window.location.href = '/notes/' + encodeURIComponent(n.summary.id);
    });
  };

  window.notesToggleCheck = function(lineIdx, checked){
    var ta = document.getElementById('ne-content');
    if (!ta || ta.readOnly) return;
    var lines = ta.value.split('\n');
    if (lineIdx >= 0 && lineIdx < lines.length) {
      lines[lineIdx] = lines[lineIdx].replace(/^(\s*-\s+\[)[ xX](\])/, '$1' + (checked ? 'x' : ' ') + '$2');
      ta.value = lines.join('\n');
      notesScheduleSave();
    }
  };

  window.notesInsert = function(prefix, suffix){
    var ta = document.getElementById('ne-content');
    if (!ta || ta.readOnly) return;
    var s = ta.selectionStart || 0, e = ta.selectionEnd || 0;
    if (!suffix && / $/.test(prefix)) {
      // Line formats (headings, lists) belong at the start of the line.
      var ls = ta.value.lastIndexOf('\n', s - 1) + 1;
      var line = ta.value.slice(ls);
      var stripped = line.replace(/^(#{1,4} |[-*] \[[ xX]\] |[-*] |\d{1,4}\. )/, '');
      var removed = line.length - stripped.length;
      ta.value = ta.value.slice(0, ls) + prefix + stripped;
      ta.focus();
      var pos = Math.max(ls + prefix.length, s - removed + prefix.length);
      ta.selectionStart = ta.selectionEnd = pos;
      notesScheduleSave();
      return;
    }
    var sel = ta.value.slice(s, e);
    ta.value = ta.value.slice(0, s) + prefix + sel + (suffix || '') + ta.value.slice(e);
    ta.focus();
    ta.selectionStart = s + prefix.length;
    ta.selectionEnd = s + prefix.length + sel.length;
    notesScheduleSave();
  };

  window.notesNewNote = function(folderId){
    api('/api/notes', {
      method: 'POST',
      body: JSON.stringify({ folder_id: folderId || null, content: '# ' })
    }).then(function(r){ return r.json(); }).then(function(n){
      window.location.href = '/notes/' + encodeURIComponent(n.summary.id);
    });
  };

  window.notesTogglePin = function(){
    if (!active) return;
    api('/api/notes/' + encodeURIComponent(active.summary.id), {
      method: 'PUT',
      body: JSON.stringify({ pinned: !active.summary.pinned, expected_version: version })
    }).then(function(r){
      if (r.ok) window.location.reload();
    });
  };

  window.notesTrash = function(){
    if (!active || !confirm(L.confirmTrash)) return;
    api('/api/notes/' + encodeURIComponent(active.summary.id), { method: 'DELETE' })
      .then(function(){ window.location.href = '/notes'; });
  };

  window.notesRestore = function(id){
    api('/api/notes/' + encodeURIComponent(id) + '/restore', { method: 'POST' })
      .then(function(){ window.location.href = '/notes/' + encodeURIComponent(id); });
  };

  window.notesPurge = function(id){
    if (!confirm(L.confirmPurge)) return;
    api('/api/notes/' + encodeURIComponent(id) + '/purge', { method: 'DELETE' })
      .then(function(){ window.location.href = '/notes?view=trash'; });
  };

  window.notesDownloadMd = function(){
    if (!active) return;
    var ta = document.getElementById('ne-content');
    var blob = new Blob([ta ? ta.value : active.content], { type: 'text/markdown;charset=utf-8' });
    var a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = fileBase() + '.md';
    a.click();
    if (typeof closeCtxMenus === 'function') closeCtxMenus();
  };

  function fileBase(){
    var t = (active.summary.title || 'note').replace(/^[#\s]+/, '');
    return (t || 'note').replace(/[\\/:*?"<>|]+/g, '').replace(/\s+/g, ' ').trim().slice(0, 80) || 'note';
  }
  window.notesExportDrive = function(){
    if (!active) return;
    if (typeof closeCtxMenus === 'function') closeCtxMenus();
    var inp = document.getElementById('ne-export-path');
    inp.value = '/' + fileBase() + '.md';
    document.getElementById('m-note-export').classList.add('open');
    setTimeout(function(){ inp.focus(); inp.setSelectionRange(1, inp.value.length - 3); }, 30);
  };
  window.notesSubmitExport = function(e){
    e.preventDefault();
    var dst = document.getElementById('ne-export-path').value.trim();
    if (!dst) return;
    api('/api/notes/' + encodeURIComponent(active.summary.id) + '/export-drive', {
      method: 'POST',
      body: JSON.stringify({ path: dst })
    }).then(function(r){
      if (r.status === 403) throw new Error(L.exportDenied);
      if (r.status === 409 || r.status === 404) throw new Error(L.exportMissing);
      if (!r.ok) throw new Error('HTTP ' + r.status);
      return r.json();
    }).then(function(res){
      notesCloseModals();
      setStatus(L.exported + res.path);
    }).catch(function(err){ alert(err.message); });
  };

  function uploadImageFile(file){
    if (!active || !file) return;
    api('/api/notes/' + encodeURIComponent(active.summary.id) + '/assets', {
      method: 'POST',
      rawBody: true,
      body: file
    }).then(function(r){
      if (!r.ok) throw new Error('HTTP ' + r.status);
      return r.json();
    }).then(function(asset){
      notesInsert('![' + (file.name || 'image') + '](' + asset.url + ')', '');
    }).catch(function(e){ alert(e.message); });
  }

  window.notesPickImage = function(){
    var inp = document.getElementById('ne-img-input');
    if (inp) inp.click();
  };
  window.notesOnImageSelected = function(inp){
    if (inp.files && inp.files[0]) uploadImageFile(inp.files[0]);
    inp.value = '';
  };

  window.notesOpenNewFolder = function(){
    document.getElementById('nf-name').value = '';
    document.getElementById('m-note-folder').classList.add('open');
  };
  window.notesCreateFolder = function(e){
    e.preventDefault();
    var name = document.getElementById('nf-name').value.trim();
    if (!name) return;
    api('/api/notes/folders', { method: 'POST', body: JSON.stringify({ name: name }) })
      .then(function(r){ return r.json(); })
      .then(function(f){ window.location.href = '/notes/folder/' + encodeURIComponent(f.id); });
  };
  window.notesDeleteFolder = function(id){
    if (!confirm(L.confirmDelFolder)) return;
    api('/api/notes/folders/' + encodeURIComponent(id), { method: 'DELETE' })
      .then(function(){ window.location.href = '/notes'; });
  };

  window.notesOpenShare = function(kind, id){
    if (typeof closeCtxMenus === 'function') closeCtxMenus();
    document.getElementById('ns-kind').value = kind;
    document.getElementById('ns-id').value = id;
    document.getElementById('m-note-share').classList.add('open');
    var base = kind === 'folder' ? '/api/notes/folders/' + encodeURIComponent(id) + '/shares' : '/api/notes/' + encodeURIComponent(id) + '/shares';
    Promise.all([
      api(base).then(function(r){ return r.json(); }),
      api('/api/share-targets').then(function(r){ return r.json(); })
    ]).then(function(res){
      var shares = res[0] || [];
      var tg = res[1] || { users: [], groups: [] };
      var sel = document.getElementById('ns-target');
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
      document.getElementById('ns-shares-list').innerHTML = shares.length ? shares.map(function(s){
        var p = s.perm === 'write' ? L.write : L.read;
        return '<div class="share-row">' +
          '<span>' + esc(s.target_name) + ' · <span class="muted">' + esc(p) + '</span></span>' +
          '<button type="button" class="btn-outline btn-sm" onclick="notesDeleteShare(\'' + esc(kind) + '\',\'' + esc(id) + '\',\'' + esc(s.id) + '\')">' + esc(L.remove) + '</button></div>';
      }).join('') : '<div class="hint" style="padding:.4rem .55rem">' + esc(L.noShares) + '</div>';
    });
  };
  window.notesAddShare = function(e){
    e.preventDefault();
    var kind = document.getElementById('ns-kind').value;
    var id = document.getElementById('ns-id').value;
    var val = document.getElementById('ns-target').value || '';
    var parts = val.split(':');
    if (parts.length < 2) return;
    var perm = document.getElementById('ns-perm').value;
    var base = kind === 'folder' ? '/api/notes/folders/' + encodeURIComponent(id) + '/shares' : '/api/notes/' + encodeURIComponent(id) + '/shares';
    api(base, {
      method: 'POST',
      body: JSON.stringify({ target_kind: parts[0], target_id: parts.slice(1).join(':'), perm: perm })
    }).then(function(){ notesOpenShare(kind, id); });
  };
  window.notesDeleteShare = function(kind, id, sid){
    var base = kind === 'folder' ? '/api/notes/folders/' + encodeURIComponent(id) + '/shares/' : '/api/notes/' + encodeURIComponent(id) + '/shares/';
    api(base + encodeURIComponent(sid), { method: 'DELETE' }).then(function(){ notesOpenShare(kind, id); });
  };
  window.notesCloseModals = function(){
    document.querySelectorAll('.modal-backdrop.open').forEach(function(m){ m.classList.remove('open'); });
  };

  var ta = document.getElementById('ne-content');
  if (ta) {
    ta.addEventListener('paste', function(e){
      if (!e.clipboardData || !e.clipboardData.files || !e.clipboardData.files.length) return;
      var f = e.clipboardData.files[0];
      if (f && f.type && f.type.startsWith('image/')) {
        e.preventDefault();
        uploadImageFile(f);
      }
    });
    ta.addEventListener('drop', function(e){
      if (!e.dataTransfer || !e.dataTransfer.files || !e.dataTransfer.files.length) return;
      var f = e.dataTransfer.files[0];
      if (f && f.type && f.type.startsWith('image/')) {
        e.preventDefault();
        uploadImageFile(f);
      }
    });
    updatePreview();
  }

  var ws = document.getElementById('ne-workspace');
  if (ws) {
    var saved = localStorage.getItem('mokka_notes_mode');
    var mode = ws.dataset.defaultMode === 'preview' ? 'preview' : (saved || ws.dataset.defaultMode || 'split');
    notesSetMode(mode, true);
    window.addEventListener('resize', function(){
      notesSetMode(ws.dataset.defaultMode === 'preview' ? 'preview' : (localStorage.getItem('mokka_notes_mode') || 'split'), true);
    });
  }

  var search = document.getElementById('notes-search');
  if (search) {
    search.addEventListener('input', function(){
      var q = search.value.trim().toLowerCase(), any = false;
      document.querySelectorAll('#notes-cards .note-card').forEach(function(c){
        var show = !q || (c.getAttribute('data-search') || '').indexOf(q) >= 0;
        c.hidden = !show;
        any = any || show;
      });
      var nm = document.querySelector('.notes-nomatch');
      if (nm) nm.hidden = any;
    });
  }

  document.addEventListener('keydown', function(e){
    if (e.key === 'Escape') notesCloseModals();
    if ((e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey && document.activeElement === ta && ta && !ta.readOnly) {
      if (e.key === 'b') { e.preventDefault(); notesInsert('**', '**'); }
      if (e.key === 'i') { e.preventDefault(); notesInsert('*', '*'); }
    }
  });
})();
