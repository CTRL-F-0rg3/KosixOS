" :make dla xore — `xore build <plik>`; błędy w formacie
"   error[E0203]: cannot find name
"   --> src/main.xore:2:19
if exists('current_compiler')
  finish
endif
let current_compiler = 'xore'

if exists(':CompilerSet') != 2
  command -nargs=* CompilerSet setlocal <args>
endif

CompilerSet makeprg=xore\ build\ %:S
CompilerSet errorformat=
      \%-Gerror:\ could\ not\ compile%.%#,
      \%Eerror[%[A-Z0-9]%#]:\ %m,
      \%Eerror:\ %m,
      \%Wwarning[%[A-Z0-9]%#]:\ %m,
      \%Wwarning:\ %m,
      \%C-->\ %f:%l:%c,
      \%-C%.%#,
      \%-G%.%#
