-- Joins Neovim's index.txt with our choices (in.tsv, out.tsv) into commands.tsv.
-- Run: nvim -u NONE -i NONE -n -l build.lua path/to/index.txt
local here = arg[0]:match('^(.*)/') or '.'
local sections = {
  { '1. Insert mode', 'insert' }, { '2. Normal mode', 'normal' }, { '2.1 ', 'text-object' }, { '2.2 ', 'window' },
  { '2.3 ', 'bracket' }, { '2.4 ', 'g' }, { '2.5 ', 'z' }, { '2.6 ', 'operator-pending' }, { '3. Visual', 'visual' },
  { '4. Command-line', 'command-line' }, { '5. Terminal', nil }, { '6. EX', nil },
}
local rows, seen, mode = {}, {}, nil
local function add(m, keys, text)
  keys = vim.trim(keys):gsub('^%["x%]', '')
  local id = m .. '\t' .. keys
  if seen[id] then return end
  seen[id] = true
  rows[#rows + 1] = { mode = m, keys = keys, text = text }
end

for line in io.lines(arg[1]) do
  if line:match('^%d%.') then
    mode = nil
    for _, s in ipairs(sections) do if vim.startswith(line, s[1]) then mode = s[2] end end
  elseif line:match('^commands in completion') or line:match('^commands in wildmenu') then
    mode = 'completion-menu'
  elseif line:match('^commands in CTRL%-X') then
    mode = 'insert'
  elseif mode then
    local tagged = line:match('^|%S+|%s*(.*)') or line:match('^%*<%S+%*%s*(.*)')
    -- an untagged row starts with one tab; deeper lines continue the text above
    local rest = tagged or line:match('^\t(%S.*)')
    if rest then
      local keys, text = rest:match('^(.-)%s*\t%s*(.*)$')
      if not keys then keys, text = rest, '' end
      -- the index writes one tag's keys in quotes and trims nothing after a narrow column
      keys = keys:gsub('^"``"$', '``'):gsub('%s%s.*$', '')
      -- narrow columns are parted by one space instead of a tab
      if keys:match('^CTRL%-V {number} ') then keys, text = 'CTRL-V {number}', keys:sub(17) end
      if tagged or not text:match('not used') and not text:match('reserved') and not keys:match('^<Space> to') and not keys:match('^Meta') then
        add(mode, keys, text)
      end
    end
  end
end

-- Neovim's own default mappings are not in the index; ask the running editor.
for _, m in ipairs({ 'n', 'x', 'o', 'i' }) do
  for _, map in ipairs(vim.api.nvim_get_keymap(m)) do
    if not map.lhs:match('^<Plug>') then
      add('mapping-' .. m, (map.lhs:gsub(' ', '<Space>')), map.desc or map.rhs or '')
    end
  end
end

local function read(name)
  local t = {}
  for line in io.lines(here .. '/' .. name) do
    if line ~= '' and not line:match('^# ') then t[#t + 1] = line end
  end
  return t
end

local chosen, group = {}, nil
for _, line in ipairs(read('in.tsv')) do
  if line:match('^@%S+ %d+ ') then
    group = vim.split(line:sub(2), ' ')
  else
    local keys = vim.split(line, '\t')[1]
    local id = group[1] .. '\t' .. keys
    assert(not chosen[id], 'twice in in.tsv: ' .. id)
    chosen[id] = { intent = group[2], family = group[3], safe = 'yes', reason = '' }
    -- rows the index leaves out because they come from a mapping, or because it lists only what differs
    if not seen[id] then print('not in the index', group[1], keys) end
    add(group[1], keys, '')
  end
end

-- out.tsv: mode (or *), a Lua pattern for the keys, safe, reason. The first match wins.
local out = {}
for _, line in ipairs(read('out.tsv')) do
  local f = vim.split(line, '\t')
  if f[1] == '+ex' then
    add('ex', f[2], '')
    f = { 'ex', '^' .. vim.pesc(f[2]) .. '$', f[3], f[4] }
  end
  assert(#f == 4, line)
  out[#out + 1] = f
end

local used, missing = {}, 0
io.output(here .. '/commands.tsv')
io.write('mode\tkeys\tintent\tfamily\tgenerator\treason\n')
for _, r in ipairs(rows) do
  local c = chosen[r.mode .. '\t' .. r.keys]
  if not c then
    for _, f in ipairs(out) do
      if (f[1] == '*' or f[1] == r.mode) and r.keys:match(f[2]) then
        c = { intent = 'out', family = '-', safe = f[3], reason = f[4] }
        used[f] = true
        break
      end
    end
  end
  if c then
    io.write(table.concat({ r.mode, r.keys, c.intent, c.family, c.safe, c.reason }, '\t'), '\n')
  else
    missing = missing + 1
    print('undecided', r.mode, r.keys, r.text)
  end
end
for _, f in ipairs(out) do if not used[f] then print('unused rule', f[1], f[2]) end end
print(#rows .. ' rows, ' .. missing .. ' undecided')
