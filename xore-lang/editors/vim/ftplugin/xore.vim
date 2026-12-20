" Ustawienia dla plików xore.
if exists('b:did_ftplugin')
  finish
endif
let b:did_ftplugin = 1

setlocal commentstring=//\ %s
setlocal comments=s1:/*,mb:*,ex:*/,://
setlocal expandtab shiftwidth=4 softtabstop=4 tabstop=4
setlocal suffixesadd=.xro,.xrh,.xore
setlocal matchpairs+=<:>

" :make buduje bieżący program (`xore build`), błędy trafiają na listę quickfix.
compiler xore

let b:undo_ftplugin = 'setlocal commentstring< comments< expandtab< shiftwidth< softtabstop< tabstop< suffixesadd< matchpairs<'
