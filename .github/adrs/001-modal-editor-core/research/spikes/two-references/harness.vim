" Typed after the keys of a case: 0x1f takes the state, 0x1e walks the undo list and quits.
" Both work in every mode through <Cmd>, which does not leave the mode.
let g:out = []

func! Put(name, value)
  call add(g:out, a:name .. ' ' .. string(a:value))
endfunc

func! Snap()
  call Put('mode', mode(1))
  call Put('recording', reg_recording())
  call Put('text', getline(1, '$'))
  " With incsearch the cursor is only a preview while a pattern is being typed.
  if mode() == 'c' | return | endif
  call Put('cursor', getcurpos()[1:3])
  call Put('want', getcurpos()[4])
  for r in split('" 0 1 2 3 4 5 6 7 8 9 - a b c d e f g h i j k l m n o p q r s t u v w x y z . /')
    call Put('reg' .. r, [getreg(r, 1, 1), getregtype(r)])
  endfor
  call Put('regptr', get(getreginfo('"'), 'points_to', ''))
  for m in split('a b c d e f g h i j k l m n o p q r s t u v w x y z [ ] < > ^ . '' ', ' ')
    call Put('mark' .. m, getpos("'" .. m)[1:3])
  endfor
  call Put('visualmode', visualmode())
endfunc

func! Walk(name, command)
  let steps = []
  while len(steps) < 200
    let seq = undotree().seq_cur
    exe 'silent! ' .. a:command
    if undotree().seq_cur == seq | break | endif
    call add(steps, [getline(1, '$'), line('.'), col('.')])
  endwhile
  call Put(a:name, steps)
endfunc

func! End()
  if empty(g:out)
    " The state key was eaten by an unfinished command.
    call Put('mode', 'pending')
  else
    call Walk('undo', 'undo')
    call Walk('redo', 'redo')
  endif
  call writefile(g:out, $OUT)
  qall!
endfunc

exe "noremap \x1f <Cmd>call Snap()<CR>"
exe "noremap! \x1f <Cmd>call Snap()<CR>"
exe "noremap \x1e <Cmd>call End()<CR>"
exe "noremap! \x1e <Cmd>call End()<CR>"

" Hazards are dead keys in both editors, in case a failed command lets later keys run as commands.
for k in ['<C-W>', '<C-Z>', '<C-]>', '<C-T>', 'K', '!', 'ZZ', 'ZQ', 'gQ', 'gx', 'gf', 'gF', 'q:', 'q/', 'q?']
  exe 'nnoremap ' .. k .. ' <Nop>'
  exe 'xnoremap ' .. k .. ' <Nop>'
endfor
" With showmode an error in Visual or Insert mode is held on the screen for seconds.
set noshowmode shell=/usr/bin/false keywordprg=:echo

if !has('nvim') && $ROUTE != ''
  " Without a terminal Vim still takes Esc [ or Esc ] for the start of a terminal reply, and CTRL-H for the Backspace key.
  set noesckeys ttimeoutlen=0 t_RV= t_u7= t_RB= t_RF= t_RC= t_RS= t_kb= t_kD=
endif

" The keys must go in as typed input. With -s neither editor closes an undo step between commands, so one u takes back everything.
" They must also go in one at a time. Keys that are already waiting are inserted as one string, which moves the '. mark.
" A timer fires while the editor waits for a key, so it does not run ahead. $ROUTE is empty when a real terminal types.
let g:keys = $ROUTE == '' ? [] : split(join(readfile('keys', 'b'), "\n"), '\zs')

func! Feed(timer)
  if empty(g:keys) | return | endif
  call feedkeys(remove(g:keys, 0), 't')
  call timer_start(0, 'Feed')
endfunc

if $ROUTE == 'burst'
  call feedkeys(join(g:keys, ''), 't')
elseif $ROUTE == 'feed'
  call timer_start(0, 'Feed')
elseif $ROUTE == 'input'
  " A Vim script timer does not fire while Neovim waits for the character of f, so this one runs in the event loop.
  " It sends a key once the last one is read and 3 ms have passed, or after 15 ms if a mapping such as [b may hold it.
  " After some errors Neovim sleeps for up to a second, and keys sent into that are taken in one gulp.
  lua << trim END
    local keys, timer, sent, read, idle = vim.g.keys, vim.uv.new_timer(), 0, 0, 0
    vim.on_key(function(_, typed) if typed and typed ~= '' then read = sent end end)
    timer:start(1, 1, function()
      idle = idle + 1
      local held = keys[sent] and keys[sent]:match('[][gqZ]')
      if idle < (read == sent and 3 or held and 15 or 1500) then return end
      sent, idle = sent + 1, 0
      if keys[sent] then vim.api.nvim_input(keys[sent] == '<' and '<lt>' or keys[sent]) else timer:stop() end
    end)
  END
endif
