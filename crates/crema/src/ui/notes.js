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
    exportPrompt: 'Target Drive path (e.g. /Notes/note.md):',
    exported: 'Exported to Drive: ',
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
    exportPrompt: 'Zielpfad in Dateien (z. B. /Notizen/notiz.md):',
    exported: 'Nach Dateien exportiert: ',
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

  function inlineMd(s){
    var out = esc(s);
    out = out.replace(/!\[([^\]]*)\]\(([^)]+)\)/g, function(_, alt, u){
      var su = safeUrl(u);
      return su ? '<img src="' + esc(su) + '" alt="' + alt + '"/>' : '';
    });
    out = out.replace(/\[([^\]]+)\]\(([^)]+)\)/g, function(_, lbl, u){
      var su = safeUrl(u);
      return su ? '<a href="' + esc(su) + '" target="_blank" rel="noopener noreferrer">' + lbl + '</a>' : lbl;
    });
    out = out.replace(/`([^`]+)`/g, '<code>$1</code>');
    out = out.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
    out = out.replace(/\*([^*]+)\*/g, '<em>$1</em>');
    return out;
  }

  function renderMd(md){
    var lines = String(md || '').split('\n');
    var out = [], inCode = false, codeBuf = [];
    for (var i = 0; i < lines.length; i++) {
      var line = lines[i];
      if (line.trim().startsWith('```')) {
        if (!inCode) { inCode = true; codeBuf = []; }
        else { inCode = false; out.push('<pre><code>' + esc(codeBuf.join('\n')) + '</code></pre>'); }
        continue;
      }
      if (inCode) { codeBuf.push(line); continue; }
      var mCheck = line.match(/^\s*-\s+\[([ xX])\]\s+(.*)$/);
      if (mCheck) {
        var done = mCheck[1].toLowerCase() === 'x';
        out.push('<div class="check-item"><input type="checkbox" ' + (done ? 'checked ' : '') + 'onchange="notesToggleCheck(' + i + ',this.checked)"/><span>' + inlineMd(mCheck[2]) + '</span></div>');
        continue;
      }
      var mH = line.match(/^(#{1,4})\s+(.*)$/);
      if (mH) {
        var lvl = mH[1].length;
        out.push('<h' + lvl + '>' + inlineMd(mH[2]) + '</h' + lvl + '>');
        continue;
      }
      if (line.trim() === '') { out.push('<br/>'); continue; }
      out.push('<p style="margin:.35rem 0">' + inlineMd(line) + '</p>');
    }
    if (inCode) out.push('<pre><code>' + esc(codeBuf.join('\n')) + '</code></pre>');
    return out.join('');
  }

  function api(url, opts){
    opts = opts || {};
    opts.credentials = 'same-origin';
    if (!opts.rawBody) {
      opts.headers = Object.assign({ 'Content-Type': 'application/json' }, opts.headers || {});
    }
    return fetch(url, opts);
  }

  function setStatus(txt){
    var el = document.getElementById('ne-status');
    if (el) el.textContent = txt;
  }

  function updatePreview(){
    var ta = document.getElementById('ne-content');
    var pv = document.getElementById('ne-preview');
    if (ta && pv) pv.innerHTML = renderMd(ta.value);
  }

  window.notesSetMode = function(mode){
    var ws = document.getElementById('ne-workspace');
    if (!ws) return;
    ws.classList.remove('mode-preview', 'mode-edit', 'mode-split');
    ws.classList.add('mode-' + mode);
    if (mode !== 'edit') updatePreview();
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
        setStatus(L.err);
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
      setStatus(L.err);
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
    a.download = (active.summary.title || 'note').replace(/[^\w\-]+/g, '_') + '.md';
    a.click();
  };

  window.notesExportDrive = function(){
    if (!active) return;
    var def = '/' + (active.summary.title || 'note').replace(/[^\w\-]+/g, '_') + '.md';
    var dst = prompt(L.exportPrompt, def);
    if (!dst) return;
    api('/api/notes/' + encodeURIComponent(active.summary.id) + '/export-drive', {
      method: 'POST',
      body: JSON.stringify({ path: dst })
    }).then(function(r){
      if (!r.ok) throw new Error('HTTP ' + r.status);
      return r.json();
    }).then(function(res){
      alert(L.exported + res.path);
    }).catch(function(e){ alert(e.message); });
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
        o.textContent = '[Group] ' + g.name;
        sel.appendChild(o);
      });
      document.getElementById('ns-shares-list').innerHTML = shares.map(function(s){
        var p = s.perm === 'write' ? L.write : L.read;
        return '<div style="display:flex;justify-content:space-between;align-items:center;padding:.35rem .5rem;border:1px solid var(--border);border-radius:8px">' +
          '<span>' + esc(s.target_name) + ' · ' + esc(p) + '</span>' +
          '<button type="button" class="btn-outline btn-sm" onclick="notesDeleteShare(\'' + esc(kind) + '\',\'' + esc(id) + '\',\'' + esc(s.id) + '\')">' + esc(L.remove) + '</button></div>';
      }).join('');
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
})();
