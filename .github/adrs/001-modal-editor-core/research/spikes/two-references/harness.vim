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
  " Fed keys have no pauses, so Vim takes Esc [ or Esc ] for the start of a terminal reply, and CTRL-H for the Backspace key.
  " Options turn most of that off, but not Esc ], so there the rest waits until Vim has read the Esc.
  set noesckeys ttimeoutlen=0 t_RV= t_u7= t_RB= t_RF= t_RC= t_RS= t_kb= t_kD=
endif

" The keys must go in as typed input. With -s neither editor closes an undo step between commands, so one u takes back everything.
" $ROUTE is empty when a real terminal types them.
let s:keys = $ROUTE == '' ? '' : join(readfile('keys', 'b'), "\n")
if $ROUTE == 'input'
  if nvim_input(substitute(s:keys, '<', '<lt>', 'g')) < len(s:keys) | cquit! | endif
elseif $ROUTE == 'feed'
  let s:parts = split(s:keys, "\x1b\\zs\\ze]")
  func! Feed(timer)
    call feedkeys(remove(s:parts, 0), 't')
    if !empty(s:parts) | call timer_start(1, 'Feed') | endif
  endfunc
  call Feed(0)
endif
