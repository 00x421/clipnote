// SPDX-License-Identifier: GPL-3.0-or-later
import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Check, ChevronDown, ChevronLeft, ChevronRight, ClipboardCopy, History, Maximize2, Plus, Search, X } from 'lucide-react';
import { useAppState } from '../../store/AppContext';
import * as api from '../../hooks/useApi';
import type { Snippet, SnippetGroup } from '../../types';
import { HorizontalStrip, centerCard } from './HorizontalStrip';
import { ALL_FILTERS } from './constants';
import './grouped-top.css';

const layoutKey = 'clipnote.top.layout';
const palette = ['#db8637', '#d85d56', '#a16bc9', '#d5a82a', '#40977e', '#568bc8', '#d7739e'];
function save(key: string, value: string) {
  try { localStorage.setItem(key, value); } catch { /* unavailable in restricted profiles */ }
}
export function readGrouped() {
  try { return localStorage.getItem(layoutKey) === 'groups'; } catch { return false; }
}
function groupColor(id: number) {
  const fallback = palette[(id - 1) % palette.length] ?? palette[0];
  try {
    const saved = localStorage.getItem('clipnote.top.color.' + id);
    return saved && palette.includes(saved) ? saved : fallback;
  } catch { return fallback; }
}

export function LayoutSwitch({ grouped, change }: { grouped: boolean; change: (value: boolean) => void }) {
  return <div role="group" aria-label="顶部快贴布局" className="top-layout-switch">
    {[false, true].map(value => <button key={String(value)} aria-pressed={grouped === value}
      title={value ? '分组版 · 剪贴板和快捷短语' : '经典版 · 剪贴板和类型筛选'}
      onClick={() => {
        change(value);
        save(layoutKey, value ? 'groups' : 'classic');
      }}>{value ? '分组版' : '经典版'}</button>)}
  </div>;
}

interface Props {
  groupId: number | null;
  selectGroup: (id: number | null) => void;
  pinned: boolean;
  collapsed: boolean;
  collapse: () => void;
  exit: () => void;
  controls: ReactNode;
  search: ReactNode;
  filter: string;
  setFilter: (filter: string) => void;
  children: ReactNode;
}

function TypePicker({ value, choose }: { value: string; choose: (id: string) => void }) {
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (open) menu.current?.querySelector<HTMLButtonElement>('[aria-checked=true]')?.focus();
  }, [open]);

  function close() {
    setOpen(false);
    trigger.current?.focus();
  }

  return <div className="type-picker" onBlur={e => {
    if (!e.currentTarget.contains(e.relatedTarget)) setOpen(false);
  }} onKeyDown={e => {
    if (!open) {
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.stopPropagation();
        e.preventDefault();
        setOpen(true);
      }
      return;
    }
    e.stopPropagation();
    if (e.key === 'Escape') { e.preventDefault(); close(); return; }
    const buttons = Array.from(menu.current!.querySelectorAll('button'));
    const index = buttons.indexOf(e.target as HTMLButtonElement);
    const steps: Record<string, number> = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -4, ArrowDown: 4 };
    const next = e.key === 'Home' ? 0 : e.key === 'End' ? buttons.length - 1 : index + steps[e.key];
    if (buttons[next]) { e.preventDefault(); buttons[next].focus(); }
  }}>
    <button ref={trigger} aria-label="筛选剪贴板类型" aria-haspopup="menu" aria-expanded={open}
      onClick={() => setOpen(!open)}>
      {ALL_FILTERS.find(f => f.id === value)?.label}<ChevronDown size={13} />
    </button>
    {open && <div ref={menu} role="menu" aria-label="剪贴板类型">
      {ALL_FILTERS.map(f => <button key={f.id} role="menuitemradio" aria-checked={value === f.id}
        tabIndex={-1} onClick={() => { choose(f.id); close(); }}>{f.label}</button>)}
    </div>}
  </div>;
}

export function GroupedTop({ groupId, selectGroup, pinned, collapsed, collapse, exit, controls,
  search, filter, setFilter, children }: Props) {
  const { state, dispatch } = useAppState();
  const groups = state.snippetGroups;
  const group = groups.find(g => g.id === groupId);
  const [query, setQuery] = useState('');
  const [editing, setEditing] = useState<SnippetGroup | 'new' | null>(null);
  const [adding, setAdding] = useState(false);
  const [busy, setBusy] = useState(false);
  const tabs = useRef<HTMLDivElement>(null);
  const drag = useRef<{ id: number; x: number } | null>(null);
  const [over, setOver] = useState<number>();
  // Refs so the drop reads the latest target (not the last rendered one) and
  // the click that follows a drag does not switch to the dragged group.
  const overRef = useRef<number | undefined>(undefined);
  const dragged = useRef(false);
  const snippets = state.snippets.filter(s => s.group_id === groupId);
  const term = query.trim().toLowerCase();
  const rows = term ? snippets.filter(s => (s.title + '\n' + s.content).toLowerCase().includes(term)) : snippets;
  const color = group ? groupColor(group.id) : palette[0];

  useEffect(() => {
    if (groupId !== null && !group) selectGroup(null);
    tabs.current?.querySelector<HTMLElement>('[aria-pressed=true]')?.scrollIntoView?.({ block: 'nearest', inline: 'nearest' });
    setQuery('');
  }, [groupId, group, selectGroup]);
  useEffect(() => {
    if (collapsed) { setAdding(false); setEditing(null); }
  }, [collapsed]);

  async function update(job: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    try { await job(); } catch { /* useApi displays the error */ }
    finally { setBusy(false); }
  }
  async function refreshGroups() {
    dispatch({ type: 'SET_SNIPPET_GROUPS', payload: await api.getSnippetGroups() });
  }
  async function refreshSnippets() {
    dispatch({ type: 'SET_SNIPPETS', payload: await api.getSnippets() });
  }
  function reorder(from: number, to: number) {
    const ids = groups.map(g => g.id);
    const index = ids.indexOf(from), target = ids.indexOf(to);
    if (index < 0 || target < 0 || index === target) return;
    ids.splice(index, 1);
    ids.splice(target, 0, from);
    void update(async () => { await api.reorderSnippetGroups(ids); await refreshGroups(); });
  }
  function remove(target: SnippetGroup) {
    const count = state.snippets.filter(s => s.group_id === target.id).length;
    if (!window.confirm('删除分组「' + target.name + '」及其中的 ' + count + ' 条短语？此操作无法撤销。')) return;
    void update(async () => {
      await api.deleteSnippetGroup(target.id);
      setEditing(null);
      if (groupId === target.id) selectGroup(null);
      await Promise.all([refreshGroups(), refreshSnippets()]);
    });
  }

  return <>
    <div style={{ display: 'contents' }} inert={!!editing || adding}>
      <div className="group-toolbar">
        <div className="group-search">
          {group ? <div className="snap-h-search">
            <Search size={13} className="snap-h-search-icon" />
            <input value={query} className="snap-search-input snap-h-search-input" placeholder="搜索当前分组"
              aria-label="搜索快捷短语" onChange={e => setQuery(e.target.value)} />
            {query && <button className="snap-search-clear" title="清空搜索" onClick={() => setQuery('')}><X size={12} /></button>}
          </div> : search}
          {!group && !collapsed && <TypePicker value={filter} choose={setFilter} />}
        </div>
        <div className="group-nav">
          <div className="group-tabs" ref={tabs} onWheel={e => { e.currentTarget.scrollLeft += e.deltaY; }}>
            <button aria-pressed={!group} onClick={() => selectGroup(null)}><History size={15} />剪贴板</button>
            {groups.map(g => <button key={g.id} aria-pressed={groupId === g.id} data-group={g.id}
              className={over === g.id ? 'drop-target' : ''} title={g.name + ' · 拖动排序，右键编辑'}
              onContextMenu={e => { e.preventDefault(); setEditing(g); }}
              onPointerDown={e => {
                if (e.button !== 0) return;
                drag.current = { id: g.id, x: e.clientX };
                dragged.current = false;
                e.currentTarget.setPointerCapture?.(e.pointerId);
              }}
              onPointerMove={e => {
                if (!drag.current || Math.abs(drag.current.x - e.clientX) < 6) return;
                dragged.current = true;
                const dest = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>('[data-group]');
                overRef.current = dest ? Number(dest.dataset.group) : undefined;
                setOver(overRef.current);
              }}
              onPointerUp={() => {
                if (drag.current && overRef.current != null) reorder(drag.current.id, overRef.current);
                drag.current = null;
                overRef.current = undefined;
                setOver(undefined);
              }}
              onPointerCancel={() => { drag.current = null; overRef.current = undefined; setOver(undefined); }}
              onClick={() => {
                if (dragged.current) { dragged.current = false; return; }
                selectGroup(g.id);
              }}>
              <i style={{ background: groupColor(g.id) }} /><span>{g.name}</span>
            </button>)}
          </div>
          <button className="snap-ctrl-btn" title="新建短语分组" onClick={() => setEditing('new')}><Plus size={16} /></button>
        </div>
        {controls}
      </div>
      {group ? <SnippetStrip key={group.id} rows={rows} color={color} query={query}
        hidden={collapsed || !!editing || adding} clear={() => setQuery('')} add={() => setAdding(true)}
        pinned={pinned} collapse={collapse} exit={exit} /> : children}
    </div>
    {(editing || adding) && <div className="group-editor-shade"><form role="dialog" aria-modal="true" aria-label={adding ? '新建短语' : '管理分组'}
      className="group-editor" noValidate onInput={e => {
        e.currentTarget.querySelector('[role="status"]')!.textContent = '';
      }} onKeyDown={e => {
        e.stopPropagation();
        if (e.key === 'Escape' && !e.nativeEvent.isComposing) { setEditing(null); setAdding(false); }
      }} onSubmit={e => {
        e.preventDefault();
        const form = new FormData(e.currentTarget);
        const name = String(form.get('name') ?? '').trim();
        const text = String(form.get('text') ?? '');
        if (adding ? !text.trim() : !name) {
          e.currentTarget.querySelector('[role="status"]')!.textContent = adding ? '请输入短语内容' : '请输入分组名称';
          e.currentTarget.querySelector<HTMLElement>('[required]')?.focus();
          return;
        }
        if (adding && group) {
          void update(async () => {
            await api.createSnippet(group.id, text, name);
            setAdding(false);
            setQuery('');
            await refreshSnippets();
          });
        } else if (editing && name) {
          void update(async () => {
            const id = editing === 'new' ? await api.createSnippetGroup(name) : editing.id;
            if (editing !== 'new' && name !== editing.name) await api.renameSnippetGroup(id, name);
            save('clipnote.top.color.' + id, String(form.get('color')));
            setEditing(null);
            await refreshGroups();
            selectGroup(id);
          });
        }
      }}>
      <div>
        <strong>{adding ? '新建短语' : editing === 'new' ? '新建分组' : '编辑分组'}</strong>
        <input name="name" autoFocus required={!adding} aria-label={adding ? '标题' : '分组名称'}
          placeholder={adding ? '标题（可选）' : '分组名称'} defaultValue={editing && editing !== 'new' ? editing.name : ''} />
      </div>
      {adding ? <textarea name="text" aria-label="短语内容" placeholder="短语内容" required /> :
        <div aria-label="分组颜色">{palette.map((value,i) => <input key={value} type="radio" name="color"
          aria-label={'颜色 ' + (i + 1)} value={value} style={{ background: value }}
          defaultChecked={value === (editing && editing !== 'new' ? groupColor(editing.id) : palette[groups.length % palette.length])} />)}</div>}
      <div>
        <span role="status" />
        {editing && editing !== 'new' && <button type="button" className="remove-group" disabled={busy} onClick={() => remove(editing)}>删除分组</button>}
        <button type="button" disabled={busy} onClick={() => { setEditing(null); setAdding(false); }}>取消</button>
        <button disabled={busy}>保存</button>
      </div>
    </form></div>}
  </>;
}

function SnippetStrip({ rows, color, query, hidden, clear, add, pinned, collapse, exit }: {
  rows: Snippet[]; color: string; query: string; hidden: boolean; clear: () => void;
  add: () => void; pinned: boolean; collapse: () => void; exit: () => void;
}) {
  const list = useRef<HTMLDivElement>(null);
  const [selected, setSelected] = useState<number>();
  const [preview, setPreview] = useState(false);
  const [copied, setCopied] = useState<number>();
  const busy = useRef(false);
  const index = rows.findIndex(row => row.id === selected);
  const current = rows[index];

  useEffect(() => {
    setSelected(undefined);
    setPreview(false);
    if (list.current) list.current.scrollLeft = 0;
  }, [query]);
  useEffect(() => { if (hidden) setPreview(false); }, [hidden]);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(undefined), 1200);
    return () => clearTimeout(timer);
  }, [copied]);

  function choose(next: number) {
    if (!rows[next]) return;
    setSelected(rows[next].id);
    if (list.current) centerCard(list.current, next, 0);
  }
  async function copy(row: Snippet) {
    try { await api.setClipboardContent(row.content); setCopied(row.id); }
    catch { /* useApi reports errors */ }
  }
  async function paste(row: Snippet) {
    if (busy.current) return;
    busy.current = true;
    try {
      await api.pasteContent(row.content, 'text', pinned);
      setPreview(false);
      clear();
      if (!pinned) collapse();
    } catch { /* keep the panel open for retry */ }
    finally { busy.current = false; }
  }

  useEffect(() => {
    if (hidden) return;
    const key = (e: KeyboardEvent) => {
      if (e.isComposing || e.defaultPrevented || e.altKey || e.metaKey) return;
      const target = e.target as HTMLElement;
      const input = target.matches?.('input,textarea,[contenteditable]');
      if (e.key === 'Escape') {
        e.preventDefault();
        if (e.repeat) return;
        if (preview) setPreview(false);
        else if (query) clear();
        else if (pinned) exit();
        else collapse();
        return;
      }
      if (e.ctrlKey && e.key.toLowerCase() === 'f') {
        e.preventDefault();
        document.querySelector<HTMLInputElement>('.group-search input')?.select();
        return;
      }
      if (input && !['ArrowUp','ArrowDown','Enter'].includes(e.key)) return;
      if (target.tagName === 'BUTTON' && ['Enter',' '].includes(e.key)) return;
      if (e.key === 'ArrowRight' || e.key === 'ArrowDown' || e.key === 'ArrowLeft' || e.key === 'ArrowUp') {
        e.preventDefault();
        if (target.tagName === 'BUTTON') target.blur();
        const forward = e.key === 'ArrowRight' || e.key === 'ArrowDown';
        choose(forward ? Math.min(rows.length - 1, index + 1) : index < 0 ? rows.length - 1 : Math.max(0, index - 1));
        return;
      }
      const item = current ?? rows[0];
      if (!item || e.repeat) return;
      if (e.key === ' ') {
        setSelected(item.id);
        setPreview(!preview);
      } else if (e.key === 'Enter') void paste(item);
      else if (e.ctrlKey && e.key.toLowerCase() === 'c' && !window.getSelection()?.toString()) void copy(item);
      else return;
      e.preventDefault();
    };
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  });

  return <div className="snap-h-list-wrap group-shelf">
    {!rows.length ? <div className="snap-empty">
      {query ? '没有匹配的短语' : '分组里还没有短语'}
      <button className="win-btn" onClick={query ? clear : add}>{query ? '清空搜索' : '新建短语'}</button>
    </div> : <>
      <HorizontalStrip listRef={list} items={rows} pinned={0} renderCard={row =>
        <article key={row.id} tabIndex={0} className={'phrase-tile' + (row.id === selected ? ' chosen' : '')}
          onFocus={() => setSelected(row.id)} onClick={() => setSelected(row.id)}
          onDoubleClick={e => { if (!(e.target as HTMLElement).closest('button')) void paste(row); }}>
          <header><strong>{row.title || '未命名短语'}</strong><i style={{ background: color }} /></header>
          <p>{row.content}</p>
          <div className="phrase-actions">
            <button title="预览短语" onClick={e => { e.currentTarget.blur(); setSelected(row.id); setPreview(true); }}><Maximize2 /></button>
            <button title="复制短语" onClick={() => copy(row)}>{copied === row.id ? <Check /> : <ClipboardCopy />}</button>
          </div>
        </article>} />
      <button className="add-phrase" title="新建短语" onClick={add}><Plus size={15} /></button>
    </>}
    {preview && current && <div role="dialog" aria-label="短语预览" className="phrase-preview">
      <header><strong>{current.title || '短语预览'}</strong>
        <button title="上一条" disabled={index <= 0} onClick={() => choose(index - 1)}><ChevronLeft /></button>
        <button title="下一条" disabled={index + 1 === rows.length} onClick={() => choose(index + 1)}><ChevronRight /></button>
        <button title="复制短语" onClick={() => copy(current)}>{copied === current.id ? <Check /> : <ClipboardCopy />}</button>
        <button onClick={() => paste(current)}>粘贴</button>
        <button title="关闭预览" onClick={() => setPreview(false)}><X /></button>
      </header>
      <pre key={current.id}>{current.content}</pre>
    </div>}
  </div>;
}
