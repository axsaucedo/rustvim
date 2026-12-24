-- Types every row of in.tsv once into its own clean Neovim and prints what it changed.
-- Run: nvim -u NONE -i NONE -n -l verify.lua [hazards|hard|safe]   (from a folder that may be written to)
local here = arg[0]:match('^(.*)/') or '.'
local nvim = vim.uv.fs_realpath(vim.v.progpath)
local cwd = vim.uv.cwd()
-- The last line of defence: the operating system refuses to start programs or to write outside this folder.
local profile = '(version 1)(allow default)(deny process-exec)(allow process-exec (literal "' .. nvim .. '"))'
  .. '(deny file-write*)(allow file-write* (subpath "' .. cwd .. '") (subpath "/dev"))'

local text = {
  'alpha beta.gamma  delta-eps zeta',
  '  indented line (a (b) c) end',
  'third [x {y} z] \'q r\' "s t" `u v` <p q>',
  '',
  'Para two starts. Second sentence here.  Third one!',
  '<a><b>tag text</b></a>',
  'last alpha 12 line',
}

local ch
local function req(...) return vim.rpcrequest(ch, ...) end
local function settle()
  local quiet, last = 0, nil
  while quiet < 4 do
    vim.wait(2)
    local m = req('nvim_get_mode')
    quiet = vim.deep_equal(m, last) and quiet + 1 or 0
    last = m
  end
  return last
end
local function start(at)
  ch = vim.fn.jobstart({ 'sandbox-exec', '-p', profile, nvim, '--embed', '--headless', '-u', 'NONE', '-i', 'NONE', '-n' }, { rpc = true })
  -- Opening a file gives a clean undo history. nvim_buf_set_lines does not: U would bring back the line from before it.
  vim.fn.writefile(text, 'text')
  req('nvim_exec2', 'set lines=24 columns=80 | edit text', {})
  local l, c = at:match('(%d+):(%d+)')
  req('nvim_win_set_cursor', 0, { tonumber(l), c - 1 })
end
local function type_keys(keys)
  if keys == '' then return end
  req('nvim_input', keys)
  settle()
end
local probe = [[
  local s = { text = vim.api.nvim_buf_get_lines(0, 0, -1, true), mode = vim.fn.mode(1) }
  local c = vim.fn.getcurpos()
  s.cursor = c[2] .. ':' .. c[3] .. (c[4] > 0 and '+' .. c[4] or '') .. ' want ' .. c[5]
  for r in ('"0123456789-abq./:'):gmatch('.') do
    local v = vim.fn.getreg(r)
    if v ~= '' then s['reg ' .. r] = vim.fn.getregtype(r):gsub('\22', '^V') .. ' ' .. vim.fn.strtrans(v) end
  end
  for m in ("abc<>[]^.'"):gmatch('.') do
    local p = vim.fn.getpos("'" .. m)
    if p[2] > 0 then s['mark ' .. m] = p[2] .. ':' .. p[3] end
  end
  if s.mode:match('^[vV\22]') then s.visual = table.concat(vim.fn.getpos('v'), ':', 2, 3) end
  if s.mode:match('^c') then s.cmdline = vim.fn.getcmdline() .. ' @' .. vim.fn.getcmdpos() end
  s.recording = vim.fn.reg_recording()
  s.undo = vim.fn.undotree().seq_cur
  local e = vim.v.errmsg
  s.error = e
  s.where = #vim.api.nvim_list_wins() .. ' windows ' .. #vim.api.nvim_list_tabpages() .. ' tabs buffer ' .. vim.api.nvim_get_current_buf()
  return s
]]
local function state()
  if req('nvim_get_mode').blocking then return { mode = 'pending' } end
  return req('nvim_exec_lua', probe, {})
end
local function run(at, ...)
  start(at)
  for _, keys in ipairs({ ... }) do type_keys(keys) end
  local s = state()
  vim.fn.jobstop(ch)
  vim.fn.jobwait({ ch })
  return s
end
local function show(v) return type(v) == 'table' and table.concat(v, '\\n') or tostring(v) end
local function diff(a, b)
  local d = {}
  for k, v in vim.spairs(vim.tbl_extend('keep', b, a)) do
    if k == 'text' then
      local x, y = a.text or {}, b.text or {}
      if a.text and b.text and not vim.deep_equal(x, y) then
        local i = 1
        while x[i] == y[i] do i = i + 1 end
        local n = 0
        while n < math.min(#x, #y) - i + 1 and x[#x - n] == y[#y - n] do n = n + 1 end
        d[#d + 1] = ('lines %d-%d become [%s]'):format(i, #x - n, table.concat(vim.list_slice(y, i, #y - n), '\\n'))
      end
    elseif not vim.deep_equal(a[k], b[k]) and not (a.mode == 'pending' and k ~= 'cursor') then
      d[#d + 1] = k .. ' ' .. show(b[k])
    end
  end
  return table.concat(d, '; ')
end

if arg[1] == 'hard' then
  local tags = {}
  for line in io.lines(vim.env.VIMRUNTIME .. '/doc/tags') do tags[vim.split(line, '\t')[1]] = true end
  for line in io.lines(here .. '/hard.tsv') do
    if not line:match('^# ') then
      local f = vim.split(line, '\t')
      text = vim.split(f[2]:gsub('\\t', '\t'), '\\n', { plain = true })
      local s = run('1:1', f[3])
      io.stdout:write(table.concat({ f[1], f[2], f[3], tags[f[4]] and '' or 'NO TAG ' .. f[4], show(s.text or { 'pending' }), s.cursor or '', s.mode, s.error or '', f[5] }, '\t'), '\n')
    end
  end
  return
end

-- Types the rows that are out but marked safe, and prints those that are not.
if arg[1] == 'safe' then
  local before = { insert = 'i', visual = 'v', ['command-line'] = '/', ['mapping-i'] = 'i', ['mapping-x'] = 'v', ['mapping-o'] = 'd' }
  local samples = { [':t'] = ':t1', [':co'] = ':co1', [':m'] = ':m2', [':k'] = ':ka', [':mark'] = ':mark a', [':delmarks'] = ':delmarks a', [':g'] = ':g/a/s//b/', [':v'] = ':v/a/s/^/b/', [':<'] = ':<lt>' }
  local n = 0
  for line in io.lines(here .. '/commands.tsv') do
    local f = vim.split(line, '\t')
    local keys = f[2]
    if f[3] == 'out' and f[5] == 'yes' and not keys:match('Mouse') and not keys:match('ScrollWheel') then
      if not f[1]:match('^mapping') then
        keys = keys:gsub('CTRL%-SHIFT%-(.)', '<C-S-%1>'):gsub('CTRL%-(.)', '<C-%1>'):gsub('> ', '>'):gsub('^g ', 'g')
      end
      keys = keys:gsub('{motion}', 'j'):gsub('{char%d?}', 'a')
      if f[1] == 'ex' then keys = (samples[keys] or keys) .. '<CR>' end
      n = n + 1
      local ok, r = pcall(function()
        start('2:7')
        req('nvim_ui_attach', 80, 24, {})
        type_keys(before[f[1]] or '')
        type_keys(keys)
        local s = state()
        return s.where == '1 windows 1 tabs buffer 1' and '' or show(s.mode) .. ' ' .. show(s.where)
      end)
      if not ok or r ~= '' then io.stdout:write(f[1], '\t', keys, '\t', ok and r or 'EDITOR GONE', '\n') end
      pcall(vim.fn.jobstop, ch)
    end
  end
  io.stdout:write(n, ' rows typed\n')
  return
end

if arg[1] == 'hazards' then
  for _, h in ipairs({
    { 'ZZ' }, { 'ZQ' }, { '<C-Z>' }, { 'K' }, { 'gx' }, { 'gf' }, { '!!date<CR>' }, { 'V!date<CR>' }, { ':!date<CR>' },
    { ':w x.txt<CR>' }, { ':w /tmp/modal-spike.txt<CR>' }, { ':q<CR>' }, { '<C-W>s' }, { '<C-W>' }, { 'q:' }, { 'q/' }, { ':<C-F>' }, { '<F1>' },
    { 'gQ' }, { '2gs' }, { 'gt' }, { '<C-^>' }, { '<C-]>' }, { 'gh' }, { 'grn' }, { 'gO' }, { ':marks<CR>' }, { 'zg' }, { 'z=' }, { 'z5<CR>' },
    { ':s/a/\\=system("date")/<CR>' }, { ':s/a/b/|!date<CR>' }, { 'cfQxZZ<Esc>' }, { 'qqAZZ<Esc>q' }, { 'iZZ<Esc>0"qD@q' },
    { 'i:!date<Esc>"qdd@q' }, { 'iiab<Esc>0D@"' }, { 'q:s/a/b/<CR>' }, { 'qaq:s/a/b/<CR>' }, { 'i<C-R>=system("date")<CR>' }, { '"=system("date")<CR>p' },
    { 'i<C-X><C-F>' }, { 'i<C-O>ZQ' }, { 'yw/<C-R>"<CR>' }, { ']b' }, { '[f' }, { ':normal ZQ<CR>' }, { '@:' }, { ':2,1s/a/b/<CR>y' }, { ':s/a/b/c<CR>' }, { 'g<lt>' }, { '[I' },
    { '/' .. ('x'):rep(90) .. '<CR>' }, { '/xyzzy<CR>' }, { '<lt>' }, { '<' },
  }) do
    local ok, r = pcall(function()
      start('1:1')
      -- with a screen attached, messages that do not fit make the editor wait for a key, as in a terminal
      req('nvim_ui_attach', 80, 24, {})
      local a = state()
      type_keys(h[1])
      vim.wait(100)
      return (diff(a, state()):gsub('\n.*', ''):sub(1, 240))
    end)
    io.stdout:write(h[1], '\t', ok and r or 'EDITOR GONE', '\n')
    pcall(vim.fn.jobstop, ch)
  end
  return
end

-- The index calls these the same. Typed from the same place they must leave the same state.
local alias = {
  normal = {
    ['<BS>'] = 'h', ['CTRL-H'] = 'h', ['<NL>'] = 'j', ['CTRL-J'] = 'j', ['CTRL-M'] = '<CR>', ['CTRL-N'] = 'j', ['CTRL-P'] = 'k', ['<Space>'] = 'l', ['+'] = '<CR>',
    ['<C-End>'] = 'G', ['<C-Home>'] = 'gg', ['<C-Left>'] = 'b', ['<C-Right>'] = 'w', ['<Down>'] = 'j', ['<End>'] = '$', ['<Home>'] = '0', ['<Left>'] = 'h',
    ['<Right>'] = 'l', ['<S-Left>'] = 'b', ['<S-Right>'] = 'w', ['<Up>'] = 'k', ['<Del>'] = 'x', ['<Insert>'] = 'ix<Esc>', C = 'c$', D = 'd$', S = 'cc', s = 'cl', x = 'dl', X = 'dh',
    Y = 'y$', ['&'] = ':&&<CR>', ['CTRL-I'] = '<Tab>',
  },
  insert = {
    ['CTRL-H'] = '<BS>', ['CTRL-I'] = '<Tab>', ['<NL>'] = '<CR>', ['CTRL-J'] = '<CR>', ['CTRL-M'] = '<CR>', ['CTRL-['] = '<Esc>', ['CTRL-Q'] = '<C-V>065',
    ['CTRL-G CTRL-J'] = '<C-G>j', ['CTRL-G <Down>'] = '<C-G>j', ['CTRL-G CTRL-K'] = '<C-G>k', ['CTRL-G <Up>'] = '<C-G>k', ['<C-Left>'] = '<S-Left>', ['<C-Right>'] = '<S-Right>',
  },
  bracket = { ['[P'] = '[p', [']P'] = '[p' },
  g = { ['g&'] = ':%s//~/&<CR>' },
  visual = { x = 'd', s = 'c', S = 'R' },
  ['command-line'] = { ['CTRL-H'] = '<BS>', ['CTRL-M'] = '<CR>', ['<NL>'] = '<CR>', ['CTRL-J'] = '<CR>', ['CTRL-['] = '<Esc>', ['CTRL-C'] = '<Esc>', ['CTRL-Q'] = '<C-V>065' },
}
for from, to in pairs({ [')'] = '(', b = '(', ['}'] = '{', B = '{', ['>'] = '<', [']'] = '[' }) do
  for _, m in ipairs({ 'visual', 'text-object' }) do
    alias[m] = alias[m] or {}
    for _, p in ipairs({ 'a', 'i' }) do alias[m][p .. from] = p .. to:gsub('<', '<lt>') end
  end
end

local mode, n, still, unlike = nil, 0, 0, 0
for line in io.lines(here .. '/in.tsv') do
  if line:match('^@%S+ %d+ ') then
    mode = line:match('^@(%S+)')
  elseif not line:match('^# ') then
    local f = vim.split(line, '\t')
    local keys, at, before, cmd = f[1], f[2], f[3] or '', f[4] or f[1]
    local a, b = run(at, before), run(at, before, cmd)
    local d = diff(a, b)
    local note = ''
    local same = alias[mode] and alias[mode][keys]
    if same then
      local x = diff(run(at, before, same), b)
      note = x == '' and 'same as ' .. same or 'UNLIKE ' .. same .. ': ' .. x
      if x ~= '' then unlike = unlike + 1 end
    end
    n = n + 1
    if d == '' then still = still + 1; d = 'NOTHING' end
    io.stdout:write(table.concat({ mode, keys, at, before, cmd, d, note }, '\t'), '\n')
  end
end
io.stderr:write(('%d rows typed, %d did nothing, %d unlike their alias\n'):format(n, still, unlike))
