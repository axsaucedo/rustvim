" The options and mappings under which Vim 9.1 and Neovim 0.11.5 are compared.
" Values are Neovim's defaults, spelled out so that neither editor's own defaults matter.
" Use: nvim -u NONE -i NONE -n -S options.vim   or   vim -Nu NONE -i NONE -n -S options.vim

" Text and bytes
set encoding=utf-8 fileencodings=ucs-bom,utf-8,default,latin1 ambiwidth=single nobomb
set fileformat=unix fileformats=unix,dos endofline fixendofline nobinary modifiable
set isident=@,48-57,_,192-255 iskeyword=@,48-57,_,192-255 isprint=@,161-255
set casemap=internal,keepascii nodelcombine nodigraph

" Indent, tabs and formatting
set autoindent nocopyindent nopreserveindent nosmartindent nocindent nolisp indentexpr= equalprg=
set cinkeys=0{,0},0),0],:,0#,!^F,o,O,e cinoptions= cinwords=if,else,while,do,for,switch
set tabstop=8 shiftwidth=8 softtabstop=0 noexpandtab smarttab noshiftround
set formatoptions=tcqj formatexpr= formatprg= textwidth=0 wrapmargin=0 nojoinspaces
let &formatlistpat = '^\s*\d\+[\]:.)}\t ]\s*'
let &comments = 's1:/*,mb:*,ex:*/,://,b:#,:%,:XCOMM,n:>,fb:-,fb:•'
set commentstring=

" Moving, selecting and changing
set backspace=indent,eol,start whichwrap=b,s nostartofline virtualedit= matchpairs=(:),{:},[:]
set paragraphs=IPLPPPQPP\ TPHPLIPpLpItpplpipbp sections=SHNHH\ HUnhsh quoteescape=\\
set selection=inclusive selectmode= keymodel= nrformats=bin,hex notildeop operatorfunc=
set undolevels=1000 undoreload=10000 noundofile clipboard= nopaste maxmapdepth=1000
" The clipboard is a variable in here and never the one of this machine. + and * are the same register, as on a Mac.
let g:kept = [[], 'v']
let s:copy = {lines, kind -> extend(g:, {'kept': [lines, kind]})}
let g:clipboard = {'name': 'kept', 'copy': {'+': s:copy, '*': s:copy}, 'paste': {'+': {-> g:kept}, '*': {-> g:kept}}, 'cache_enabled': 0}

" Search and substitute
set magic noignorecase nosmartcase wrapscan nogdefault regexpengine=0 maxmempattern=1000
set hlsearch incsearch

" Completion, only so that a stray CTRL-N means the same
set complete=.,w,b,u,t completeopt=menu,popup noinfercase

" The window, which CTRL-D, H, L and gj depend on
set lines=24 columns=80 laststatus=2 showtabline=1 cmdheight=1 window=23 scroll=0
set scrolloff=0 scrolljump=1 sidescroll=1 sidescrolloff=0 wrap nolinebreak showbreak= nobreakindent
set nonumber norelativenumber signcolumn=auto foldcolumn=0 foldmethod=manual foldenable
set nolist display=lastline conceallevel=0

" Keys and messages
set timeout timeoutlen=1000 ttimeout ttimeoutlen=50 history=10000 noshowmatch report=2
set nomodeline noautowrite hidden belloff=all more nosplitbelow shortmess=ltToOCF

" These two cannot be equal in name, only in effect.
" cpo-_ gives Neovim the cw special case. cpo-z gives Vim the cw and d special cases. Neither knows the other's flag.
" jumpoptions=clean is unknown to Vim and is about unloaded buffers only.
" inccommand is the one value here that is not Neovim's default (nosplit): its preview moves the '. and '' marks and the wanted column.
if has('nvim')
  set cpoptions=aABceFs_ jumpoptions=clean inccommand= varsofttabstop= vartabstop=
  finish
endif
set cpoptions=aABceFsz jumpoptions=

" Below: Neovim's default mappings that edit, given to Vim (help tag default-mappings).
" Q is missing: Vim cannot tell which register was recorded last, so Q is never compared.
nnoremap Y y$
nnoremap & :&&<CR>
nnoremap <C-L> <Cmd>nohlsearch<Bar>diffupdate<Bar>normal! <C-L><CR>
inoremap <C-U> <C-G>u<C-U>
inoremap <C-W> <C-G>u<C-W>
xnoremap <silent> <expr> @ mode() ==# 'V' ? ':normal! @' .. getcharstr() .. '<CR>' : '@'

" The same steps as _visual_search in Neovim's lua/vim/_defaults.lua.
func! VisualSearch(forward)
  let [pos, vpos, mode] = [getpos('.'), getpos('v'), mode()]
  let pat = getregion(pos, vpos, #{type: mode})->map({_, v -> escape(v, '\')})->join('\n')
  if pat == ''
    return "\<Esc>"
  endif
  call setreg('/', '\V' .. pat)
  let [line, col, vline, vcol] = [pos[1], pos[2], vpos[1], vpos[2]]
  let ahead = line > vline || (mode ==# 'v' && line == vline && col > vcol)
        \ || (mode ==# 'V' && col != 1) || (mode ==# "\<C-V>" && col > vcol)
  " Set outside the function, since Vim restores the search direction when a function ends (function-search-undo).
  return "\<Esc>\<Cmd>let v:searchforward = " .. a:forward .. "\<CR>" .. (v:count1 + (!a:forward && ahead)) .. 'n'
endfunc
xnoremap <expr> * VisualSearch(1)
xnoremap <expr> # VisualSearch(0)
